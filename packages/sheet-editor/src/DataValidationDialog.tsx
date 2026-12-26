/**
 * Data › Data Validation (ECMA-376 Part 1, §18.3.1.32 dataValidation): the rule of the
 * selection on three pages. The engine reads and writes the texts in the user's notation and
 * says what is wrong with a rule before anything changes.
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  SheetHost,
  SheetRange,
  ValidationProblem,
  ValidationRules,
  ValidationSpec,
} from '@blueoffice/platform';
import {
  Dialog,
  DialogButton,
  DialogButtons,
  DialogCheck,
  DialogField,
  DialogGroup,
  DialogTabs,
} from '@blueoffice/ui';
import { useEffect, useRef, useState } from 'react';
import { MessageBox, Notice } from './messageBox';
import { PickButton, useRangePick, type PickRange } from './rangePick';
import styles from './sheetDialogs.module.css';

const KINDS = ['none', 'whole', 'decimal', 'list', 'date', 'time', 'textLength', 'custom'];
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
const STYLES = ['stop', 'warning', 'information'];
/** Longest title and texts a rule can hold in the reference application. */
const MAX_TITLE = 32;
const MAX_PROMPT = 255;
const MAX_ERROR = 225;

/** Any value, no messages: what Clear All leaves. */
export const EMPTY_RULE: Required<ValidationSpec> = {
  kind: 'none',
  operator: 'between',
  formula1: '',
  formula2: '',
  allowBlank: true,
  inCellDropdown: true,
  showInput: true,
  promptTitle: '',
  prompt: '',
  showError: true,
  errorStyle: 'stop',
  errorTitle: '',
  error: '',
};

/** The names of the two boxes for a kind and comparison (`null`: no box). */
export function boxNames(kind: string, operator: string): [string | null, string | null] {
  if (kind === 'none') return [null, null];
  if (kind === 'list') return ['source', null];
  if (kind === 'custom') return ['formula', null];
  if (operator === 'between' || operator === 'notBetween') {
    if (kind === 'date') return ['startDate', 'endDate'];
    if (kind === 'time') return ['startTime', 'endTime'];
    return ['min', 'max'];
  }
  const greater = operator.startsWith('greater');
  const less = operator.startsWith('less');
  if (kind === 'date') return [greater ? 'startDate' : less ? 'endDate' : 'date', null];
  if (kind === 'time') return [greater ? 'startTime' : less ? 'endTime' : 'time', null];
  if (greater) return ['min', null];
  if (less) return ['max', null];
  return [kind === 'textLength' ? 'length' : 'value', null];
}

type Tab = 'settings' | 'input' | 'error';
type Rule = Required<ValidationSpec>;

export function DataValidationDialog({
  host,
  sheet,
  ranges,
  active,
  pick,
  onClose,
  onDone,
  fail,
}: {
  host: SheetHost;
  sheet: number;
  /** The selected ranges. */
  ranges: SheetRange[];
  active: { row: number; col: number };
  pick?: PickRange;
  onClose: () => void;
  onDone: () => void | Promise<void>;
  fail: (e: unknown) => void;
}) {
  const { t, i18n } = useTranslation();
  const [found, setFound] = useState<ValidationRules | null>(null);
  const [rule, setRule] = useState<Rule | null>(null);
  /** The rule shown is one of the sheet, so others may have the same settings. */
  const [known, setKnown] = useState(false);
  const [same, setSame] = useState(false);
  const [tab, setTab] = useState<Tab>('settings');
  const [problem, setProblem] = useState<ValidationProblem | null>(null);
  const page = useRef<HTMLDivElement>(null);
  const picker = useRangePick(pick);
  // The selection of the moment the dialog was opened: picking a range moves it.
  const [target] = useState({ sheet, ranges, active });

  useEffect(() => {
    let live = true;
    const { row, col } = target.active;
    host
      .exec<ValidationRules>({
        cmd: 'validationRules',
        sheet: target.sheet,
        ranges: target.ranges,
        row,
        col,
      })
      .then((r) => {
        if (!live || !r) return;
        setFound(r);
        if (r.coverage === 'all' || r.coverage === 'none') {
          setRule({ ...EMPTY_RULE, ...(r.rule ?? {}) });
          setKnown(!!r.rule);
        }
      })
      .catch((e: unknown) => {
        if (!live) return;
        fail(e);
        onClose();
      });
    return () => {
      live = false;
    };
    // Once, for the selection it was opened with.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  if (!found) return null;
  const title = t('sheetDlg.dv.title');
  if (!rule) {
    const empty = () => setRule(EMPTY_RULE);
    const extend = () => {
      setRule({ ...EMPTY_RULE, ...(found.rule ?? {}) });
      setKnown(true);
    };
    const cancel = { id: 'cancel', label: t('sheetDlg.cancel'), run: onClose };
    return (
      <MessageBox
        title={title}
        testId="dv-ask"
        text={t(`sheetDlg.dv.${found.coverage}`)}
        choices={
          found.coverage === 'part'
            ? [
                { id: 'yes', label: t('sheetDlg.yes'), run: extend },
                { id: 'no', label: t('sheetDlg.no'), run: empty },
                cancel,
              ]
            : [{ id: 'ok', label: t('sheetDlg.ok'), run: empty }, cancel]
        }
      />
    );
  }

  const set = (p: Partial<Rule>) => setRule((r) => (r ? { ...r, ...p } : r));
  const { kind, operator } = rule;
  const [name1, name2] = boxNames(kind, operator);
  const compares = !['none', 'list', 'custom'].includes(kind);

  const apply = async (confirmed: boolean) => {
    try {
      const r = await host.exec<{ ok: boolean } & ValidationProblem>({
        cmd: 'setValidationRule',
        sheet: target.sheet,
        ranges: target.ranges,
        row: target.active.row,
        col: target.active.col,
        spec: {
          ...rule,
          formula1: name1 ? rule.formula1 : '',
          formula2: name2 ? rule.formula2 : '',
        },
        same: same && known,
        confirmed,
      });
      if (r && !r.ok) {
        setProblem({ problem: r.problem, field: r.field });
        return;
      }
      await onDone();
      onClose();
    } catch (e) {
      fail(e);
    }
  };
  const backToField = (p: ValidationProblem) => {
    setProblem(null);
    setTab('settings');
    requestAnimationFrame(() =>
      page.current?.querySelector<HTMLInputElement>(`[data-field="${p.field}"]`)?.focus(),
    );
  };

  const box = (field: 'formula1' | 'formula2', name: string) => {
    const label = t(`sheetDlg.dv.${name}`);
    return (
      <span className={styles.row}>
        <DialogField text={label} above>
          <span className={styles.wide}>
            <input
              type="text"
              data-field={field}
              data-testid={field === 'formula1' ? 'dv-source' : 'dv-source2'}
              autoComplete="off"
              spellCheck={false}
              value={rule[field]}
              onChange={(e) => set({ [field]: e.target.value })}
            />
            {picker.available && (
              <PickButton
                name={label}
                onClick={() =>
                  void picker.start(label, rule[field], (text) => set({ [field]: text }))
                }
              />
            )}
          </span>
        </DialogField>
      </span>
    );
  };

  const settings = (
    <DialogGroup title={t('sheetDlg.dv.criteria')}>
      <div className={styles.row}>
        <div className={styles.column}>
          <DialogField text={t('sheetDlg.dv.allow')} above>
            <select
              data-testid="dv-kind"
              data-autofocus
              value={kind}
              onChange={(e) => set({ kind: e.target.value })}
            >
              {KINDS.map((k) => (
                <option key={k} value={k}>
                  {t(`sheetDlg.dv.kinds.${k}`)}
                </option>
              ))}
            </select>
          </DialogField>
          <DialogField text={t('sheetDlg.dv.data')} above>
            <select
              data-testid="dv-operator"
              value={operator}
              disabled={!compares}
              onChange={(e) => set({ operator: e.target.value })}
            >
              {OPERATORS.map((o) => (
                <option key={o} value={o}>
                  {t(`sheetDlg.dv.ops.${o}`)}
                </option>
              ))}
            </select>
          </DialogField>
        </div>
        <div className={styles.checks}>
          <DialogCheck
            text={t('sheetDlg.dv.blank')}
            testId="dv-blank"
            checked={rule.allowBlank}
            disabled={kind === 'none'}
            onChange={(allowBlank) => set({ allowBlank })}
          />
          {kind === 'list' && (
            <DialogCheck
              text={t('sheetDlg.dv.dropdown')}
              testId="dv-dropdown"
              checked={rule.inCellDropdown}
              onChange={(inCellDropdown) => set({ inCellDropdown })}
            />
          )}
        </div>
      </div>
      {name1 && box('formula1', name1)}
      {name2 && box('formula2', name2)}
      {kind === 'list' && (
        <p className={styles.hint}>
          {t('sheetDlg.dv.sourceHint', { sep: i18n.language === 'vi-VN' ? ';' : ',' })}
        </p>
      )}
    </DialogGroup>
  );

  const words = (
    on: boolean,
    keys: { title: 'promptTitle' | 'errorTitle'; text: 'prompt' | 'error' },
    names: { title: string; text: string },
    max: number,
  ) => (
    <>
      <DialogField text={t(names.title)} above>
        <input
          type="text"
          data-testid={`dv-${keys.title}`}
          maxLength={MAX_TITLE}
          disabled={!on}
          value={rule[keys.title]}
          onChange={(e) => set({ [keys.title]: e.target.value })}
        />
      </DialogField>
      <DialogField text={t(names.text)} above>
        <textarea
          rows={5}
          data-testid={`dv-${keys.text}`}
          maxLength={max}
          disabled={!on}
          value={rule[keys.text]}
          onChange={(e) => set({ [keys.text]: e.target.value })}
        />
      </DialogField>
    </>
  );

  const input = (
    <>
      <DialogCheck
        text={t('sheetDlg.dv.showInput')}
        testId="dv-show-input"
        checked={rule.showInput}
        onChange={(showInput) => set({ showInput })}
      />
      <DialogGroup title={t('sheetDlg.dv.whenSelected')} className={styles.column}>
        {words(
          rule.showInput,
          { title: 'promptTitle', text: 'prompt' },
          { title: 'sheetDlg.dv.inputTitle', text: 'sheetDlg.dv.inputText' },
          MAX_PROMPT,
        )}
      </DialogGroup>
    </>
  );

  const error = (
    <>
      <DialogCheck
        text={t('sheetDlg.dv.showError')}
        testId="dv-show-error"
        checked={rule.showError}
        onChange={(showError) => set({ showError })}
      />
      <DialogGroup title={t('sheetDlg.dv.whenInvalid')}>
        <div className={styles.row}>
          <div className={styles.column}>
            <DialogField text={t('sheetDlg.dv.style')} above>
              <select
                data-testid="dv-style"
                value={rule.errorStyle}
                disabled={!rule.showError}
                onChange={(e) => set({ errorStyle: e.target.value })}
              >
                {STYLES.map((s) => (
                  <option key={s} value={s}>
                    {t(`sheetDlg.dv.styles.${s}`)}
                  </option>
                ))}
              </select>
            </DialogField>
            <AlertIcon style={rule.errorStyle} />
          </div>
          <div className={`${styles.column} ${styles.grow}`}>
            {words(
              rule.showError,
              { title: 'errorTitle', text: 'error' },
              { title: 'sheetDlg.dv.errorTitle', text: 'sheetDlg.dv.errorText' },
              MAX_ERROR,
            )}
          </div>
        </div>
      </DialogGroup>
    </>
  );

  const tabs = (['settings', 'input', 'error'] as const).map((id) => ({
    id,
    label: t(`sheetDlg.dv.tab.${id}`),
  }));
  return (
    <>
      <Dialog
        open={!picker.picking}
        dense
        width={484}
        onOpenChange={(o) => !o && onClose()}
        title={title}
        testId="dv-dialog"
        footer={
          <DialogButtons
            testId="dv-ok"
            onOk={() => void apply(false)}
            onCancel={onClose}
            ok={t('sheetDlg.ok')}
            cancel={t('sheetDlg.cancel')}
          >
            <DialogButton
              text={t('sheetDlg.dv.clear')}
              testId="dv-clear"
              onClick={() => setRule(EMPTY_RULE)}
            />
          </DialogButtons>
        }
      >
        <DialogTabs label={title} testId="dv-tab" value={tab} onChange={setTab} tabs={tabs} />
        <div
          ref={page}
          className={styles.page}
          role="tabpanel"
          aria-label={tabs.find((x) => x.id === tab)?.label}
        >
          {tab === 'settings' ? settings : tab === 'input' ? input : error}
          {tab === 'settings' && (
            <div className={styles.last}>
              <DialogCheck
                text={t('sheetDlg.dv.same')}
                testId="dv-same"
                checked={same && known}
                disabled={!known}
                onChange={setSame}
              />
            </div>
          )}
        </div>
      </Dialog>
      {problem &&
        (problem.problem === 'error' ? (
          <MessageBox
            title={title}
            testId="dv-problem"
            text={t('sheetDlg.dv.problem.error')}
            choices={[
              {
                id: 'yes',
                label: t('sheetDlg.yes'),
                run: () => {
                  setProblem(null);
                  void apply(true);
                },
              },
              { id: 'no', label: t('sheetDlg.no'), run: () => backToField(problem) },
            ]}
          />
        ) : (
          <Notice
            title={title}
            testId="dv-problem"
            text={t(
              problem.problem === 'missing' && kind === 'list'
                ? 'sheetDlg.dv.problem.missingSource'
                : `sheetDlg.dv.problem.${problem.problem}`,
            )}
            onClose={() => backToField(problem)}
          />
        ))}
    </>
  );
}

/** The sign of an alert style: own drawings on the usual shapes of signs. */
function AlertIcon({ style }: { style: string }) {
  return (
    <span className={styles.styleIcon} aria-hidden="true" data-style={style}>
      <svg viewBox="0 0 40 40" width="40" height="40">
        {style === 'stop' ? (
          <>
            <circle cx="20" cy="20" r="17" fill="#c62f36" />
            <path d="M12 20h16" stroke="#fff" strokeWidth="5" strokeLinecap="round" />
          </>
        ) : style === 'warning' ? (
          <>
            <path d="M20 4 37 35H3z" fill="#f2b32a" strokeLinejoin="round" />
            <path d="M20 14v11m0 4v2.5" stroke="#3b2b00" strokeWidth="3.4" />
          </>
        ) : (
          <>
            <circle cx="20" cy="20" r="17" fill="#2b74c9" />
            <path d="M20 17v13m0-19v3" stroke="#fff" strokeWidth="4" />
          </>
        )}
      </svg>
    </span>
  );
}

/** The input message of the active cell's rule, under the cell. */
export function InputMessage({
  title,
  text,
  at,
}: {
  title: string;
  text: string;
  at: { left?: number; right?: number; top: number };
}) {
  return (
    <div className={styles.inputMessage} role="status" data-testid="dv-prompt" style={at}>
      {title && <strong>{title}</strong>}
      {text}
    </div>
  );
}
