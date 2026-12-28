import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, MathOptions, MathSettings } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import { Length } from './DocDialogs';
import styles from './Editor.module.css';
import own from './EquationOptionsDialog.module.css';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;

const DEFAULTS_KEY = 'bo.doc.mathDefaults';

/** Equation settings of new documents (Equation Options › Set As Default). */
export interface MathDefaults {
  settings: MathSettings;
  autoBuild: boolean;
}

export function loadMathDefaults(): MathDefaults | null {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(DEFAULTS_KEY) ?? 'null');
    return v && typeof v === 'object' && 'settings' in v ? (v as MathDefaults) : null;
  } catch {
    return null;
  }
}

function saveMathDefaults(v: MathDefaults): void {
  try {
    localStorage.setItem(DEFAULTS_KEY, JSON.stringify(v));
  } catch {
    // Storage unavailable (private mode): only this document gets the settings.
  }
}

/** Equation Options (launcher of Conversions): the equation settings the document carries
 * (ECMA-376 Part 1, §22.1.2.62 mathPr) and whether typed equations are built up. */
export function EquationOptionsDialog({
  run,
  query,
  language,
  onMathAutoCorrect,
  onClose,
}: {
  run: Run;
  query: Run;
  language: string;
  /** Opens the lists of Math AutoCorrect, once these options are applied. */
  onMathAutoCorrect?: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [o, setO] = useState<MathOptions | null>(null);
  useEffect(() => {
    let live = true;
    void query({ cmd: 'mathOptions' }).then((r) => {
      if (live && r?.mathOptions) setO(r.mathOptions);
    });
    return () => {
      live = false;
    };
  }, [query]);
  if (!o) return null;
  const s = o.settings;
  const set = (p: Partial<MathSettings>) => setO({ ...o, settings: { ...s, ...p } });
  const key = (k: string) => t(`equation.optionsDialog.${k}`);
  const check = (
    id: string,
    checked: boolean,
    onChange: (on: boolean) => void,
    disabled = false,
  ) => (
    <label className={own.line}>
      <input
        type="checkbox"
        data-testid={`eq-options-${id}`}
        checked={checked}
        disabled={disabled}
        onChange={(e) => onChange(e.target.checked)}
      />
      <span>{key(id)}</span>
    </label>
  );
  const radios = <V extends string>(
    name: string,
    value: V,
    options: readonly (readonly [V, string])[],
    onChange: (v: V) => void,
  ) => (
    <div role="radiogroup" aria-label={key(name)}>
      <div>{key(name)}</div>
      {options.map(([v, label]) => (
        <label key={v} className={`${own.line} ${own.inner}`}>
          <input
            type="radio"
            name={`eq-options-${name}`}
            data-testid={`eq-options-${label}`}
            checked={value === v}
            onChange={() => onChange(v)}
          />
          <span>{key(label)}</span>
        </label>
      ))}
    </div>
  );
  const select = <V extends string>(
    id: string,
    value: V,
    options: readonly (readonly [V, string])[],
    onChange: (v: V) => void,
    disabled = false,
  ) => (
    <label className={own.line}>
      <span>{key(id)}</span>
      <select
        data-testid={`eq-options-${id}`}
        value={value}
        disabled={disabled}
        onChange={(e) => {
          const picked = options.find(([v]) => v === e.target.value);
          if (picked) onChange(picked[0]);
        }}
      >
        {options.map(([v, label]) => (
          <option key={v} value={v}>
            {label}
          </option>
        ))}
      </select>
    </label>
  );
  const off = !s.displayDefaults;
  const apply = () => {
    onClose();
    void run({ cmd: 'setMathOptions', settings: s, autoBuild: o.autoBuild });
  };
  return (
    <Dialog
      open
      onOpenChange={(open) => !open && onClose()}
      title={key('title')}
      width={480}
      testId="equation-options-dialog"
      footer={
        <>
          <button
            type="button"
            className={styles.dialogButton}
            data-testid="equation-options-default"
            title={key('setDefaultHint')}
            onClick={() => {
              saveMathDefaults({ settings: s, autoBuild: o.autoBuild });
              apply();
            }}
          >
            {key('setDefault')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="equation-options-ok"
            onClick={apply}
          >
            {t('layout.ok')}
          </button>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('layout.cancel')}
          </button>
        </>
      }
    >
      <fieldset className={own.group}>
        <legend>{key('general')}</legend>
        {select(
          'font',
          s.font,
          o.fonts.map((f) => [f, f] as const),
          (font) => set({ font }),
        )}
        {check('autoBuild', o.autoBuild, (autoBuild) => setO({ ...o, autoBuild }))}
        {onMathAutoCorrect && (
          <button
            type="button"
            className={`${styles.dialogButton} ${own.lists}`}
            data-testid="eq-options-math-autocorrect"
            onClick={() => {
              apply();
              onMathAutoCorrect();
            }}
          >
            {t('mathAutoCorrect.open')}
          </button>
        )}
        {check('smallFrac', s.smallFrac, (smallFrac) => set({ smallFrac }))}
        {select(
          'break',
          s.breakBin,
          [
            ['before', key('before')],
            ['after', key('after')],
            ['repeat', key('duplicate')],
          ],
          (breakBin) => set({ breakBin }),
        )}
        {select(
          'subtraction',
          s.breakBinSub,
          [
            ['--', '− −'],
            ['+-', '+ −'],
            ['-+', '− +'],
          ],
          (breakBinSub) => set({ breakBinSub }),
          s.breakBin !== 'repeat',
        )}
      </fieldset>
      <fieldset className={own.group}>
        <legend>{key('display')}</legend>
        {radios(
          'integrals',
          s.intLimits,
          [
            ['subSup', 'integralsSide'],
            ['undOvr', 'integralsAbove'],
          ],
          (intLimits) => set({ intLimits }),
        )}
        {radios(
          'nary',
          s.naryLimits,
          [
            ['subSup', 'narySide'],
            ['undOvr', 'naryAbove'],
          ],
          (naryLimits) => set({ naryLimits }),
        )}
        {check('ownLine', s.displayDefaults, (displayDefaults) => set({ displayDefaults }))}
        <div className={own.inner}>
          {!off && (
            <div className={own.pair}>
              <Length
                label={key('left')}
                twips={s.leftMargin}
                language={language}
                testId="eq-options-left"
                onChange={(leftMargin) => set({ leftMargin })}
              />
              <Length
                label={key('right')}
                twips={s.rightMargin}
                language={language}
                testId="eq-options-right"
                onChange={(rightMargin) => set({ rightMargin })}
              />
            </div>
          )}
          {select(
            'justify',
            s.justify,
            (['left', 'right', 'center', 'centerGroup'] as const).map(
              (j) => [j, t(`equation.frame.justification.${j}`)] as const,
            ),
            (justify) => set({ justify }),
            off,
          )}
          {!off && (
            <>
              {radios(
                'wrap',
                s.wrapRight ? 'right' : 'indent',
                [
                  ['indent', 'wrapIndent'],
                  ['right', 'wrapRight'],
                ],
                (w) => set({ wrapRight: w === 'right' }),
              )}
              {!s.wrapRight && (
                <Length
                  label={key('indentBy')}
                  twips={s.wrapIndent}
                  language={language}
                  testId="eq-options-indent"
                  onChange={(wrapIndent) => set({ wrapIndent })}
                />
              )}
            </>
          )}
        </div>
      </fieldset>
    </Dialog>
  );
}
