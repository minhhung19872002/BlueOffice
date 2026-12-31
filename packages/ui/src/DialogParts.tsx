/**
 * The controls of the desktop-style dialogs: labels with an access key (Alt+letter), tab
 * strips, titled groups and number boxes that show and read a unit.
 */
import {
  createContext,
  useContext,
  useId,
  useState,
  type InputHTMLAttributes,
  type KeyboardEvent,
  type ReactNode,
} from 'react';
import styles from './DialogParts.module.css';

/** `&Font:` → the text before the access key, the key and the text after (`&&` = `&`). */
export function splitAccel(text: string): { before: string; key: string; after: string } {
  const m = /^((?:[^&]|&&)*)&([^&\s])([\s\S]*)$/.exec(text);
  const plain = (s: string) => s.replace(/&&/g, '&');
  return m
    ? { before: plain(m[1]!), key: m[2]!, after: plain(m[3]!) }
    : { before: plain(text), key: '', after: '' };
}

/** The text without the access key mark. */
export function accelText(text: string): string {
  const { before, key, after } = splitAccel(text);
  return before + key + after;
}

/** A label whose access key (the letter after `&`) is underlined and works with Alt. */
export function Accel({ text }: { text: string }) {
  const { before, key, after } = splitAccel(text);
  if (!key) return <span>{before}</span>;
  return (
    <span data-accel={key.toLowerCase()}>
      {before}
      <u>{key}</u>
      {after}
    </span>
  );
}

const CONTROL = 'input, select, textarea, button, [tabindex]';

/** What the access key on `label` leads to: the control the label names, or its button. */
function controlOf(label: Element): HTMLElement | null {
  const button = label.closest<HTMLElement>('button, [role="tab"], [role="option"]');
  if (button) return button;
  const owner = label.closest('label');
  const control = owner?.control ?? owner?.querySelector<HTMLElement>(CONTROL);
  if (control) return control;
  // A caption beside its control (a list, a row of pictures).
  return label.closest('[data-accel-group]')?.querySelector<HTMLElement>(CONTROL) ?? null;
}

const usable = (el: HTMLElement | null): el is HTMLElement =>
  !!el &&
  !(el as HTMLInputElement).disabled &&
  el.getAttribute('aria-disabled') !== 'true' &&
  // A page of the dialog that is not shown.
  !el.closest('[hidden]');

/** Keys of a dialog: Alt+letter, Enter for the default button, Ctrl+Tab for the next page. */
export function dialogKeyDown(e: KeyboardEvent<HTMLElement>): void {
  const root = e.currentTarget;
  // Keys of a dialog opened from this one arrive through the React tree: not ours.
  if (e.defaultPrevented || !root.contains(e.target as Node)) return;
  if (e.altKey && !e.ctrlKey && !e.metaKey) {
    const letter = /^(?:Key|Digit)(.)$/.exec(e.code)?.[1] ?? (e.key.length === 1 ? e.key : '');
    if (!letter) return;
    const found = [...root.querySelectorAll('[data-accel]')]
      .filter((l) => l.getAttribute('data-accel') === letter.toLowerCase())
      .map(controlOf)
      .filter(usable);
    if (found.length === 0) return;
    e.preventDefault();
    e.stopPropagation();
    // Several controls with one key: the next one each time.
    const at = found.indexOf(document.activeElement as HTMLElement);
    const el = found[(at + 1) % found.length]!;
    el.focus();
    // A shared key only goes to a button; pages of the dialog open at once.
    if (el instanceof HTMLButtonElement) {
      if (found.length === 1 || el.getAttribute('role') === 'tab') el.click();
    } else if (el instanceof HTMLInputElement) {
      if (el.type === 'checkbox' || el.type === 'radio') {
        if (found.length === 1) el.click();
      } else el.select();
    }
    return;
  }
  if (e.ctrlKey && (e.key === 'Tab' || e.key === 'PageDown' || e.key === 'PageUp')) {
    const tabs = [...root.querySelectorAll<HTMLElement>('[role="tab"]')];
    if (tabs.length < 2) return;
    e.preventDefault();
    const at = tabs.findIndex((t) => t.getAttribute('aria-selected') === 'true');
    const step = e.shiftKey || e.key === 'PageUp' ? -1 : 1;
    const next = tabs[(at + step + tabs.length) % tabs.length]!;
    next.click();
    next.focus();
    return;
  }
  if (e.key === 'Enter' && !e.ctrlKey && !e.shiftKey && !e.nativeEvent.isComposing) {
    const el = e.target as HTMLElement;
    if (el.closest('button, textarea, a, [contenteditable="true"]') && !el.matches('[role="tab"]'))
      return;
    const ok = root.querySelector<HTMLButtonElement>('button[data-default]:not(:disabled)');
    if (!ok) return;
    e.preventDefault();
    // A number box keeps what was typed when it loses the focus.
    ok.focus();
    ok.click();
  }
}

/** The page strip of a dialog. `testId` prefixes the ids of the tabs. */
export function DialogTabs<T extends string>({
  tabs,
  value,
  onChange,
  testId,
  label,
}: {
  tabs: readonly { id: T; label: string }[];
  value: T;
  onChange: (id: T) => void;
  testId: string;
  label: string;
}) {
  return (
    <div
      role="tablist"
      aria-label={label}
      className={styles.tabs}
      onKeyDown={(e) => {
        const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
        if (!step) return;
        e.preventDefault();
        const at = tabs.findIndex((t) => t.id === value);
        const next = tabs[(at + step + tabs.length) % tabs.length]!;
        onChange(next.id);
        e.currentTarget.querySelector<HTMLElement>(`[data-tab="${next.id}"]`)?.focus();
      }}
    >
      {tabs.map((t) => (
        <button
          key={t.id}
          type="button"
          role="tab"
          aria-selected={t.id === value}
          tabIndex={t.id === value ? 0 : -1}
          data-tab={t.id}
          data-testid={`${testId}-${t.id}`}
          className={styles.tab}
          onClick={() => onChange(t.id)}
        >
          <Accel text={t.label} />
        </button>
      ))}
    </div>
  );
}

/** A titled group: its name and a rule, as in desktop dialogs. */
export function DialogGroup({
  title,
  children,
  className,
}: {
  title: string;
  children: ReactNode;
  className?: string;
}) {
  const id = useId();
  return (
    <div role="group" aria-labelledby={id} className={styles.group}>
      <div id={id} className={styles.groupTitle}>
        <Accel text={title} />
      </div>
      <div className={className ? `${styles.groupBody} ${className}` : styles.groupBody}>
        {children}
      </div>
    </div>
  );
}

/** Twips per unit a length can be typed in. */
const LENGTHS: Record<string, number> = {
  '"': 1440,
  in: 1440,
  cm: 1440 / 2.54,
  mm: 144 / 2.54,
  pt: 20,
  pi: 240,
};

/** What a number box counts in. */
export interface SpinUnit {
  /** Shown after the number (`"`, ` cm`, ` pt`, `%`). */
  suffix: string;
  /** Model units in one shown unit. */
  per: number;
  /** Change of the arrows, in shown units. */
  step: number;
  /** The model value is a length in twips: other length units can be typed. */
  length?: boolean;
}

/** Lengths (twips) in inches for en-US, in centimetres elsewhere. */
export const lengthUnit = (language: string): SpinUnit =>
  language === 'en-US'
    ? { suffix: '"', per: 1440, step: 0.1, length: true }
    : { suffix: ' cm', per: 567, step: 0.1, length: true };
/** Spacing (twips) in points. */
export const POINTS: SpinUnit = { suffix: ' pt', per: 20, step: 6, length: true };

const round = (n: number) => Math.round(n * 100) / 100;

/** Shown text of a model value. */
export function spinText(value: number | null, unit: SpinUnit): string {
  return value === null ? '' : `${round(value / unit.per)}${unit.suffix}`;
}

/** The model value of a typed text (`1.5`, `1,5 cm`, `12pt`); null when it is not a number. */
export function parseSpin(text: string, unit: SpinUnit): number | null {
  const m = /^\s*([+-]?(?:\d+(?:[.,]\d*)?|[.,]\d+))\s*(.*?)\s*$/.exec(text);
  if (!m) return null;
  const n = Number(m[1]!.replace(',', '.'));
  const typed = m[2]!.toLowerCase();
  if (typed && typed !== unit.suffix.trim().toLowerCase()) {
    const per = unit.length ? LENGTHS[typed] : undefined;
    return per === undefined ? null : Math.round(n * per);
  }
  return Math.round(n * unit.per);
}

/** A number box with its unit and arrows. An empty box has no value (`null`). */
export function Spin({
  value,
  onChange,
  unit,
  min = 0,
  max = 31680,
  testId,
  disabled,
  autoFocus,
  label,
  emptyAt = 0,
  placeholder,
}: {
  value: number | null;
  onChange: (value: number) => void;
  unit: SpinUnit;
  /** Limits in model units. */
  min?: number;
  max?: number;
  testId?: string;
  disabled?: boolean;
  /** The dialog opens with the focus here. */
  autoFocus?: boolean;
  /** Accessible name when no label element holds the box. */
  label?: string;
  /** Where the arrows of an empty box start. */
  emptyAt?: number;
  /** Shown in an empty box (`Auto`). */
  placeholder?: string;
}) {
  // The text being typed; the value otherwise.
  const [typed, setTyped] = useState<string | null>(null);
  const clamp = (n: number) => Math.min(max, Math.max(min, n));
  const step = (dir: 1 | -1) => {
    const from = (typed === null ? value : parseSpin(typed, unit)) ?? emptyAt;
    const by = unit.step * unit.per;
    // To the next multiple of the step, as the reference does (8 pt → 12 pt).
    const at = from / by;
    const next = dir > 0 ? Math.floor(at + 1e-3) + 1 : Math.ceil(at - 1e-3) - 1;
    setTyped(null);
    onChange(clamp(Math.round(next * by)));
  };
  const box: InputHTMLAttributes<HTMLInputElement> = {
    role: 'spinbutton',
    'aria-label': label,
    'aria-valuemin': round(min / unit.per),
    'aria-valuemax': round(max / unit.per),
    'aria-valuenow': value === null ? undefined : round(value / unit.per),
    'aria-valuetext': value === null ? undefined : spinText(value, unit),
  };
  return (
    <span className={styles.spin} data-disabled={disabled || undefined}>
      <input
        {...box}
        type="text"
        inputMode="decimal"
        autoComplete="off"
        data-testid={testId}
        data-autofocus={autoFocus || undefined}
        disabled={disabled}
        placeholder={placeholder}
        value={typed ?? spinText(value, unit)}
        onChange={(e) => {
          setTyped(e.target.value);
          const v = parseSpin(e.target.value, unit);
          if (v !== null) onChange(clamp(v));
        }}
        onBlur={() => setTyped(null)}
        onKeyDown={(e) => {
          if (e.key !== 'ArrowUp' && e.key !== 'ArrowDown') return;
          e.preventDefault();
          step(e.key === 'ArrowUp' ? 1 : -1);
        }}
      />
      <span className={styles.arrows} aria-hidden="true">
        <button type="button" tabIndex={-1} disabled={disabled} onClick={() => step(1)}>
          <svg viewBox="0 0 8 5" width="8" height="5">
            <path d="M1 4 4 1l3 3z" fill="currentColor" />
          </svg>
        </button>
        <button type="button" tabIndex={-1} disabled={disabled} onClick={() => step(-1)}>
          <svg viewBox="0 0 8 5" width="8" height="5">
            <path d="M1 1l3 3 3-3z" fill="currentColor" />
          </svg>
        </button>
      </span>
    </span>
  );
}

const ButtonLabels = createContext(() => ({ ok: 'OK', cancel: 'Cancel', close: 'Close dialog' }));
/**
 * Texts of the OK and Cancel buttons of [`DialogButtons`] below and of the × of every dialog, in
 * the language of the moment.
 */
export const DialogButtonLabels = ButtonLabels.Provider;
export const useDialogLabels = () => useContext(ButtonLabels)();

/** The button row: other buttons on the left, OK (Enter) and Cancel (Esc) on the right. */
export function DialogButtons({
  onOk,
  onCancel,
  testId,
  ok,
  okDisabled,
  cancel,
  children,
}: {
  onOk: () => void;
  onCancel: () => void;
  /** Test id of the OK button. */
  testId: string;
  ok?: string;
  okDisabled?: boolean;
  cancel?: string;
  children?: ReactNode;
}) {
  const labels = useDialogLabels();
  return (
    <div className={styles.buttons}>
      {children}
      <span className={styles.space} />
      <button
        type="button"
        className={styles.button}
        data-default
        data-testid={testId}
        disabled={okDisabled}
        onClick={onOk}
      >
        <Accel text={ok ?? labels.ok} />
      </button>
      <button type="button" className={styles.button} onClick={onCancel}>
        <Accel text={cancel ?? labels.cancel} />
      </button>
    </div>
  );
}

/** A plain button of a dialog (`Tabs…`, `Options…`). */
export function DialogButton({
  text,
  onClick,
  testId,
  disabled,
  icon,
  iconOnly,
}: {
  text: string;
  onClick: () => void;
  testId?: string;
  disabled?: boolean;
  icon?: ReactNode;
  /** The text is the button's name, its picture is shown. */
  iconOnly?: boolean;
}) {
  return (
    <button
      type="button"
      className={styles.button}
      data-testid={testId}
      data-icon={iconOnly ? 'only' : icon ? '' : undefined}
      aria-label={iconOnly ? accelText(text) : undefined}
      title={iconOnly ? accelText(text) : undefined}
      disabled={disabled}
      onClick={onClick}
    >
      {icon}
      {!iconOnly && <Accel text={text} />}
    </button>
  );
}

/** A check box with its label. `checked` = `null`: the selection has both states. */
export function DialogCheck({
  text,
  checked,
  onChange,
  testId,
  disabled,
  autoFocus,
}: {
  text: string;
  checked: boolean | null;
  onChange: (on: boolean) => void;
  testId?: string;
  disabled?: boolean;
  autoFocus?: boolean;
}) {
  return (
    <label className={styles.check} data-disabled={disabled || undefined}>
      <input
        type="checkbox"
        data-testid={testId}
        data-autofocus={autoFocus || undefined}
        ref={(el) => {
          if (el) el.indeterminate = checked === null;
        }}
        checked={checked === true}
        disabled={disabled}
        onChange={(e) => onChange(e.target.checked)}
      />
      <Accel text={text} />
    </label>
  );
}

/** A label and its control side by side (or the label above with `above`). */
export function DialogField({
  text,
  above,
  children,
  width,
  reverse,
}: {
  text: string;
  above?: boolean;
  /** The control first (a radio button and its name). */
  reverse?: boolean;
  children: ReactNode;
  /** Width of the label in px, so that the controls of a column line up. */
  width?: number;
}) {
  return (
    <label className={above ? styles.fieldAbove : styles.field}>
      {reverse && children}
      <span style={width ? { width, flex: 'none' } : undefined}>
        <Accel text={text} />
      </span>
      {!reverse && children}
    </label>
  );
}

/** Pictures to choose one from (alignment, borders…), each with its name. */
export function DialogPicks<T extends string>({
  options,
  value,
  onChange,
  label,
  testId,
  vertical,
}: {
  options: readonly { id: T; label: string; picture: ReactNode }[];
  value: T | null;
  onChange: (id: T) => void;
  label: string;
  testId: string;
  vertical?: boolean;
}) {
  const name = useId();
  return (
    <div
      role="radiogroup"
      aria-label={label}
      className={vertical ? styles.picksDown : styles.picks}
    >
      {options.map((o) => (
        <label key={o.id} className={styles.pick}>
          <input
            type="radio"
            name={name}
            data-testid={`${testId}-${o.id}`}
            checked={value === o.id}
            onChange={() => onChange(o.id)}
          />
          <span className={styles.picture} aria-hidden="true">
            {o.picture}
          </span>
          <Accel text={o.label} />
        </label>
      ))}
    </div>
  );
}
