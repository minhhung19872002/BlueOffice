/**
 * Function Arguments: the arguments of one call of a formula in boxes, each with its value, and
 * the help text of the box in use. A function put into a box opens in the same dialog; the row
 * of names above leads back to the calls around it. Values come from the engine
 * (`evaluateText`), which stores nothing.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { SheetHost, TextValue } from '@blueoffice/platform';
import { Accel, Dialog, DialogButtons, DialogGroup } from '@blueoffice/ui';
import { useEffect, useId, useRef, useState } from 'react';
import {
  callsOf,
  needsQuotes,
  pathTo,
  plainArgument,
  relativeRef,
  trimmedArgs,
  withArgs,
} from './functionCall';
import { recentFunctions, rememberFunction } from './functionCategories';
import css from './functionDialogs.module.css';
import {
  argKind,
  argumentWord,
  boxCount,
  describe,
  functionInfo,
  helpKey,
  paramAt,
} from './functionInfo';
import { InsertFunctionDialog } from './InsertFunctionDialog';
import { Notice } from './messageBox';
import { PickButton, useRangePick, type PickRange } from './rangePick';

/** The call the dialog opens on: `from` is the offset of its name in `text`. */
export interface FunctionCallTarget {
  text: string;
  from: number;
  sheet: number;
  row: number;
  col: number;
}

/** Functions whose value is another one each time the sheet is calculated. */
const VOLATILE = /\b(?:RAND|RANDBETWEEN|RANDARRAY|NOW)\(/i;

export function FunctionArgumentsDialog({
  host,
  target,
  decimal,
  pick,
  onText,
  onOk,
  onClose,
}: {
  host: SheetHost;
  target: FunctionCallTarget;
  /** Decimal sign of the numbers typed. */
  decimal: string;
  pick?: PickRange;
  /** The formula as it stands, for the formula bar. */
  onText?: (text: string) => void;
  onOk: (text: string) => void;
  onClose: () => void;
}) {
  const { t, i18n } = useTranslation();
  const id = useId();
  // The formula when this call was opened, and what its boxes hold since then: half-typed
  // arguments never have to be read back.
  const [at, setAt] = useState({ base: target.text, from: target.from });
  const [args, setArgs] = useState<string[]>(() => argsAt(target.text, target.from));
  const [focus, setFocus] = useState(0);
  const [values, setValues] = useState<{ args: (TextValue | null)[]; call: TextValue | null }>({
    args: [],
    call: null,
  });
  const [whole, setWhole] = useState<TextValue | null>(null);
  const [more, setMore] = useState(false);
  const [problem, setProblem] = useState(false);
  const boxes = useRef<HTMLDivElement>(null);
  const focusBox = useRef<number | null>(null);
  const picker = useRangePick(pick, true);

  const name = callsOf(at.base).find((c) => c.from === at.from)?.name ?? '';
  const info = functionInfo(name);
  const text = withArgs(
    at.base,
    at.from,
    args.map((a) => plainArgument(a, decimal)),
  );
  const typed = trimmedArgs(args).length;
  const count = boxCount(info, args);
  const path = pathTo(text, at.from);
  const { sheet, row, col } = target;

  useEffect(() => onText?.(text), [onText, text]);

  // The values follow the typing.
  const typing = JSON.stringify([name, args, text]);
  useEffect(() => {
    let live = true;
    const value = (formula: string) =>
      formula.trim()
        ? host
            .exec<TextValue>({ cmd: 'evaluateText', sheet, row, col, formula })
            .catch((): TextValue => ({ ok: false, value: null, error: null }))
        : Promise.resolve(null);
    const id = setTimeout(() => {
      const [fn, list, formula] = JSON.parse(typing) as [string, string[], string];
      const plain = trimmedArgs(list).map((a) => plainArgument(a, decimal));
      void Promise.all([
        Promise.all(plain.map(value)),
        value(`${fn}(${plain.join(',')})`),
        value(formula),
      ]).then(([each, call, all]) => {
        if (!live) return;
        setValues({ args: each, call });
        setWhole(all);
      });
    }, 60);
    return () => {
      live = false;
      clearTimeout(id);
    };
  }, [host, sheet, row, col, typing, decimal]);

  // After a jump to another call or a new function: its first box.
  useEffect(() => {
    if (focusBox.current === null || picker.picking || more) return;
    const el = boxes.current?.querySelector<HTMLInputElement>(
      `[data-arg="${String(focusBox.current)}"]`,
    );
    focusBox.current = null;
    el?.focus();
    el?.select();
  });

  const open = (base: string, from: number, box = 0) => {
    setAt({ base, from });
    setArgs(argsAt(base, from));
    setValues({ args: [], call: null });
    setFocus(box);
    focusBox.current = box;
  };
  const set = (i: number, value: string) =>
    setArgs((old) => {
      const next = [...old];
      while (next.length <= i) next.push('');
      next[i] = value;
      return next;
    });

  /** Leaving a box: words the engine does not know as a name become text. */
  const leave = (i: number) => {
    const value = args[i] ?? '';
    if (!needsQuotes(value)) return;
    void host
      .exec<TextValue>({ cmd: 'evaluateText', sheet, row, col, formula: value.trim() })
      .then((r) => {
        if (r?.ok && r.value !== '#NAME?') return;
        setArgs((old) =>
          old[i] === value ? old.map((a, k) => (k === i ? `"${value.trim()}"` : a)) : old,
        );
      })
      .catch(() => undefined);
  };

  /** Puts `NAME()` into the box in use and opens it. */
  const nest = (fn: string) => {
    rememberFunction(fn);
    const next = [...args];
    while (next.length <= focus) next.push('');
    next[focus] = `${fn}()`;
    const plain = next.map((a) => plainArgument(a, decimal));
    const base = withArgs(at.base, at.from, plain);
    // The new call: the first one at or after the start of this argument.
    const before = plain.slice(0, focus).reduce((n, a) => n + a.length + 1, 0);
    const start = at.from + name.length + 1 + before;
    const call = callsOf(base).find((c) => c.from >= start && c.name === fn);
    if (call) open(base, call.from);
  };

  const shownValue = (v: TextValue | null | undefined, formula: string): string => {
    if (!v) return '';
    if (VOLATILE.test(formula)) return t('sheetDlg.fn.volatile');
    return v.ok ? (v.value ?? '') : t('sheetDlg.fn.invalid');
  };

  const param = (i: number) => (info ? paramAt(info, i, typed) : undefined);
  const wordOf = (i: number) => param(i)?.name ?? `value${String(i + 1)}`;
  const own = info?.group === 'user';
  const nameOf = (i: number) => (own ? wordOf(i) : argumentWord(t, wordOf(i)));
  const missing = Array.from({ length: count }, (_, i) => i).find(
    (i) => info && param(i)?.optional === false && !(args[i] ?? '').trim(),
  );
  const help = own ? '' : `sheetFnHelp.arg.${helpKey(wordOf(focus))}`;
  const nested = callsOf(`=${args[focus] ?? ''}`)[0];

  const ok = () => {
    host
      .exec<{ error: unknown }>({ cmd: 'checkFormula', formula: text })
      .then((r) => {
        if (r?.error) setProblem(true);
        else onOk(text);
      })
      .catch(() => setProblem(true));
  };

  return (
    <>
      <Dialog
        open={!picker.picking}
        dense
        width={620}
        onOpenChange={(o) => !o && onClose()}
        title={t('sheetDlg.fn.argsTitle')}
        testId="function-arguments"
        footer={<DialogButtons testId="function-arguments-ok" onOk={ok} onCancel={onClose} />}
      >
        <div className={css.args}>
          <div className={css.top}>
            <nav aria-label={t('sheetDlg.fn.path')} className={css.path}>
              {path.map((c, i) => (
                <span key={c.from}>
                  {i > 0 && <span aria-hidden="true"> › </span>}
                  <button
                    type="button"
                    aria-current={c.from === at.from ? 'step' : undefined}
                    title={t('sheetDlg.fn.nestedOpen', { name: c.name })}
                    data-testid={`function-path-${String(i)}`}
                    onClick={() => c.from !== at.from && open(text, c.from)}
                  >
                    {c.name}
                  </button>
                </span>
              ))}
            </nav>
            {count > 0 && (
              <label className={css.nest}>
                <Accel text={t('sheetDlg.fn.nested')} />
                <select
                  value=""
                  data-testid="function-nest"
                  onChange={(e) => {
                    const v = e.currentTarget.value;
                    if (v === '…') setMore(true);
                    else if (v) nest(v);
                  }}
                >
                  <option value="">{t('sheetDlg.fn.nestedPick')}</option>
                  {recentFunctions().map((n) => (
                    <option key={n} value={n}>
                      {n}
                    </option>
                  ))}
                  <option value="…">{t('sheetDlg.fn.nestedMore')}</option>
                </select>
              </label>
            )}
          </div>
          <DialogGroup title={info?.name ?? name}>
            <div className={css.boxes} ref={boxes}>
              {count === 0 && <p className={css.empty}>{t('sheetDlg.fn.noArgs')}</p>}
              {Array.from({ length: count }, (_, i) => {
                const p = param(i);
                const label = nameOf(i);
                const value = args[i] ?? '';
                const v = values.args[i];
                const result = value.trim() ? shownValue(v, value) : '';
                return (
                  <div className={css.arg} key={i}>
                    <label
                      htmlFor={`${id}-${String(i)}`}
                      data-required={p?.optional === false || undefined}
                    >
                      {label}
                    </label>
                    <input
                      id={`${id}-${String(i)}`}
                      data-arg={i}
                      data-autofocus={i === 0 || undefined}
                      data-testid={`function-arg-${String(i)}`}
                      type="text"
                      autoComplete="off"
                      spellCheck={false}
                      value={value}
                      aria-required={p?.optional === false}
                      aria-describedby={`${id}-value-${String(i)} ${id}-help`}
                      onFocus={() => setFocus(i)}
                      onBlur={() => leave(i)}
                      onChange={(e) => set(i, e.currentTarget.value)}
                    />
                    <PickButton
                      name={label}
                      onClick={() =>
                        void picker.start(label, value, (got) => {
                          setFocus(i);
                          focusBox.current = i;
                          set(i, relativeRef(got));
                        })
                      }
                    />
                    <output
                      id={`${id}-value-${String(i)}`}
                      data-testid={`function-value-${String(i)}`}
                      data-invalid={(!!value.trim() && !!v && !v.ok) || undefined}
                      title={result}
                    >
                      <span aria-hidden="true">= </span>
                      {value.trim() ? (
                        result
                      ) : (
                        <em>{t(`sheetDlg.fn.kind.${p && !own ? argKind(p.name) : 'any'}`)}</em>
                      )}
                    </output>
                  </div>
                );
              })}
            </div>
            <div className={css.callValue} data-testid="function-call-value">
              <span aria-hidden="true">= </span>
              {missing === undefined && shownValue(values.call, name + '(' + args.join(','))}
            </div>
          </DialogGroup>
          <div className={css.about}>
            <p>{describe(t, name)}</p>
            {count > 0 && (
              <p id={`${id}-help`} className={css.help} data-testid="function-help">
                <strong>{nameOf(focus)}</strong>
                {param(focus) && (
                  <span className={css.need}>
                    {' '}
                    ({t(param(focus)!.optional ? 'sheetDlg.fn.optional' : 'sheetDlg.fn.required')})
                  </span>
                )}
                {help && i18n.exists(help) && <> – {t(help)}</>}
              </p>
            )}
            {nested && functionInfo(nested.name) && (
              <button
                type="button"
                className={css.link}
                data-testid="function-open-nested"
                title={t('sheetDlg.fn.nestedHint', { name: nested.name })}
                onClick={() => {
                  const calls = pathInto(text, at.from, focus);
                  if (calls !== null) open(text, calls);
                }}
              >
                {t('sheetDlg.fn.nestedOpen', { name: nested.name })}
              </button>
            )}
          </div>
          <div className={css.result}>
            <code title={text} data-testid="function-formula">
              {text}
            </code>
            <div role="status" data-testid="function-result">
              {t('sheetDlg.fn.result')} <strong>{shownValue(whole, text)}</strong>
            </div>
          </div>
        </div>
      </Dialog>
      {more && (
        <InsertFunctionDialog
          query={(cmd) => host.exec(cmd)}
          onInsert={nest}
          onClose={() => setMore(false)}
        />
      )}
      {problem && (
        <Notice
          title={t('sheetDlg.fn.argsTitle')}
          text={t('sheetDlg.fn.badFormula')}
          testId="function-arguments-problem"
          onClose={() => {
            setProblem(false);
            focusBox.current = values.args.findIndex((v) => v && !v.ok);
            if (focusBox.current < 0) focusBox.current = 0;
          }}
        />
      )}
    </>
  );
}

function argsAt(text: string, from: number): string[] {
  return (callsOf(text).find((c) => c.from === from)?.args ?? []).map((a) => a.trim());
}

/** Offset of the first call inside argument `box` of the call at `from`. */
export function pathInto(text: string, from: number, box: number): number | null {
  const calls = callsOf(text);
  const outer = calls.find((c) => c.from === from);
  if (!outer) return null;
  const start = outer.args.slice(0, box).reduce((n, a) => n + a.length + 1, outer.open + 1);
  const end = start + (outer.args[box]?.length ?? 0);
  return calls.find((c) => c.from >= start && c.from < end)?.from ?? null;
}
