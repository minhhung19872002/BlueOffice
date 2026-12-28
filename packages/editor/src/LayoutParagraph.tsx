import { useTranslation } from '@blueoffice/i18n';
import type { ParaFormat } from '@blueoffice/platform';
import { Icon } from '@blueoffice/ui';
import { useState } from 'react';
import styles from './Editor.module.css';

/** Twips per display unit: inches for en-US, centimetres otherwise (as the ruler). */
export function lengthUnit(language: string) {
  return language === 'en-US'
    ? { per: 1440, label: '"', step: 0.1 }
    : { per: 567, label: ' cm', step: 0.1 };
}

/** Width of a number in digits. */
const numberWidth = (text: string) =>
  Math.max(1, text.length - (/[.,]/.test(text) ? 0.6 : 0)).toFixed(1);

export function Field({
  id,
  label,
  twips,
  per,
  suffix,
  step,
  min,
  disabled,
  iconOnly,
  onCommit,
}: {
  id: string;
  label: string;
  /** `null`: several values, the box is empty and keeps them until one is typed. */
  twips: number | null;
  per: number;
  suffix: string;
  step: number;
  min: number;
  disabled: boolean;
  /** The name in the tooltip only. */
  iconOnly?: boolean;
  onCommit: (twips: number) => void;
}) {
  const shown = twips === null ? '' : Math.round((twips / per) * 100) / 100;
  const [text, setText] = useState(String(shown));
  // Being typed: a value that arrives meanwhile (the measured height of an automatic row)
  // must not take the place of what the user types.
  const [typing, setTyping] = useState(false);
  // A new value from the document replaces the text (state derived during render).
  const [prevShown, setPrevShown] = useState(shown);
  if (prevShown !== shown) {
    setPrevShown(shown);
    if (!typing) setText(String(shown));
  }
  const commit = (raw: string) => {
    setTyping(false);
    if (twips === null && !raw.trim()) return;
    const n = Number(raw.replace(',', '.'));
    // The box shows two decimals: leaving it as it is changes nothing.
    if (!Number.isFinite(n) || n === shown) return setText(String(shown));
    const tw = Math.round(Math.max(min, n) * per);
    if (twips === null || tw !== Math.round(twips)) onCommit(tw);
    else setText(String(shown));
  };
  return (
    <label className={styles.layoutField} title={iconOnly ? label.replace(/:$/, '') : undefined}>
      <Icon name={`doc.${id}`} size={16} />
      {!iconOnly && <span>{label}</span>}
      <span className={styles.layoutBox}>
        <input
          type="number"
          // As wide as the number (a point is 0.4 of a digit): the unit follows it inside the box.
          style={{ width: `calc(${numberWidth(text)}ch + 1px)` }}
          data-testid={`layout-${id}`}
          aria-label={`${label.replace(/:$/, '')} (${suffix.trim()})`}
          value={text}
          step={step}
          min={min}
          disabled={disabled}
          onChange={(e) => {
            setTyping(true);
            setText(e.target.value);
          }}
          onBlur={(e) => commit(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') commit((e.target as HTMLInputElement).value);
          }}
          // The arrow keys and spin buttons apply the new value at once, as word processors do.
          onKeyUp={(e) => {
            if (e.key === 'ArrowUp' || e.key === 'ArrowDown')
              commit((e.target as HTMLInputElement).value);
          }}
        />
        <span className={styles.layoutUnit} data-spaced={suffix.startsWith(' ') || undefined}>
          {twips === null && text === '' ? '' : suffix.trim()}
        </span>
        {/* The arrow keys do the same: the arrows are for the mouse only. */}
        <span className={styles.layoutSpin} aria-hidden="true">
          {([1, -1] as const).map((d) => (
            <span
              key={d}
              data-spin={d > 0 ? 'up' : 'down'}
              data-disabled={disabled || undefined}
              onMouseDown={(e) => {
                e.preventDefault();
                if (disabled || shown === '') return;
                const from = Number(text.replace(',', '.'));
                const n = Math.max(min, (Number.isFinite(from) ? from : shown) + d * step);
                const next = String(Math.round(n * 100) / 100);
                setText(next);
                commit(next);
              }}
            />
          ))}
        </span>
      </span>
    </label>
  );
}

/**
 * Layout › Paragraph: left / right indent and spacing before / after of the selected
 * paragraphs (ECMA-376 Part 1, §17.3.1.12 ind, §17.3.1.33 spacing).
 */
export function LayoutParagraph({
  format,
  language,
  disabled,
  run,
}: {
  format: {
    indentLeft?: number;
    indentRight?: number;
    spaceBefore?: number;
    spaceAfter?: number;
  } | null;
  language: string;
  disabled: boolean;
  run: (format: ParaFormat) => void;
}) {
  const { t } = useTranslation();
  const u = lengthUnit(language);
  return (
    <div className={styles.layoutParagraph}>
      <div className={styles.layoutColumn}>
        <div className={styles.layoutHeading}>{t('docR4.groupIndent')}</div>
        <Field
          id="indentLeft"
          label={t('docR4.left')}
          twips={format?.indentLeft ?? 0}
          per={u.per}
          suffix={u.label}
          step={u.step}
          min={-20}
          disabled={disabled}
          onCommit={(twips) => run({ kind: 'indentLeft', twips })}
        />
        <Field
          id="indentRight"
          label={t('docR4.right')}
          twips={format?.indentRight ?? 0}
          per={u.per}
          suffix={u.label}
          step={u.step}
          min={-20}
          disabled={disabled}
          onCommit={(twips) => run({ kind: 'indentRight', twips })}
        />
      </div>
      <div className={styles.layoutColumn}>
        <div className={styles.layoutHeading}>{t('docR4.groupSpacing')}</div>
        <Field
          id="spaceBefore"
          label={t('docR4.before')}
          twips={format?.spaceBefore ?? 0}
          per={20}
          suffix=" pt"
          step={6}
          min={0}
          disabled={disabled}
          onCommit={(twips) => run({ kind: 'spaceBefore', twips })}
        />
        <Field
          id="spaceAfter"
          label={t('docR4.after')}
          twips={format?.spaceAfter ?? 0}
          per={20}
          suffix=" pt"
          step={6}
          min={0}
          disabled={disabled}
          onCommit={(twips) => run({ kind: 'spaceAfter', twips })}
        />
      </div>
    </div>
  );
}
