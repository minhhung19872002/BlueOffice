import { useTranslation } from '@blueoffice/i18n';
import type { FillState, CellGradient } from '@blueoffice/platform';
import { Dialog, DialogButton, DialogButtons, DialogField, DialogGroup } from '@blueoffice/ui';
import { useId, useRef, useState } from 'react';
import styles from './formatCells.module.css';
import { PATTERNS, Sample, patternCss } from './parts';
import { hexOf, SheetColorDrop, SheetPalette } from '../themeColor';

/** What the page changed: the pattern and the colours one by one, or a gradient. */
export interface FillDraft {
  pattern?: string;
  color?: string;
  patternColor?: string;
  gradient?: CellGradient;
}

export const NO_FILL: FillState = { pattern: 'none', color: '', patternColor: '', gradient: null };

/** The fill with the changes of the page. */
export function shownFill(state: FillState | null, draft: FillDraft): FillState | null {
  if (draft.gradient) return { ...NO_FILL, gradient: draft.gradient };
  const touched = draft.pattern !== undefined || draft.color !== undefined;
  if (!state && !touched) return null;
  const base = !state || (state.gradient && touched) ? NO_FILL : state;
  const out = { ...base, ...draft, gradient: touched ? null : base.gradient };
  if (draft.color !== undefined && draft.pattern === undefined && out.pattern === 'none')
    out.pattern = draft.color ? 'solid' : 'none';
  return out;
}

/** A gradient as CSS. */
export function gradientCss(g: CellGradient): string {
  const stops = g.stops.map(([at, c]) => `#${hexOf(c)} ${at * 100}%`).join(', ');
  if (!g.path) return `linear-gradient(${g.degree + 90}deg, ${stops})`;
  const [l, r, t, b] = g.inner;
  const x = ((l + 1 - r) / 2) * 100;
  const y = ((t + 1 - b) / 2) * 100;
  return `radial-gradient(farthest-corner at ${x}% ${y}%, ${stops})`;
}

export function FillPage({
  fill,
  onChange,
}: {
  fill: FillState | null;
  onChange: (p: FillDraft) => void;
}) {
  const { t } = useTranslation();
  const [effects, setEffects] = useState(false);
  const list = useRef<HTMLDivElement>(null);
  const shown = fill ?? NO_FILL;
  const pickPattern = (pattern: string) => onChange({ pattern });
  return (
    <>
      <div className={styles.columns}>
        <div className={styles.stack}>
          <span>{t('sheetFc.background')}</span>
          <SheetPalette
            none="noColor"
            value={fill?.color ?? null}
            testId="fill-color-input"
            onPick={(c) =>
              // No colour: no pattern either.
              onChange(c ? { color: c } : { color: '', pattern: 'none', patternColor: '' })
            }
          />
          <span>
            <DialogButton
              text={t('sheetDlg.fc.fillEffects')}
              testId="format-cells-effects"
              onClick={() => setEffects(true)}
            />
          </span>
        </div>
        <div className={`${styles.stack} ${styles.grow}`}>
          <DialogField text={t('sheetDlg.fc.patternColor')} above>
            <SheetColorDrop
              value={shown.patternColor || null}
              mixed={!fill}
              onChange={(c) =>
                onChange({
                  patternColor: c ?? '',
                  // A colour alone shows nothing: it needs a pattern to draw.
                  ...(shown.pattern === 'none' && c ? { pattern: 'lightUp' } : {}),
                })
              }
              testId="format-cells-pattern-color"
              label={t('sheetFc.patternColor')}
            />
          </DialogField>
          <span>{t('sheetFc.patternStyle')}</span>
          <div
            ref={list}
            role="radiogroup"
            aria-label={t('sheetFc.patternStyle')}
            className={styles.patterns}
            onKeyDown={(e) => {
              const step = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: 6, ArrowUp: -6 }[e.key];
              if (!step) return;
              e.preventDefault();
              const at = PATTERNS.indexOf(shown.pattern as (typeof PATTERNS)[number]);
              const to = PATTERNS[Math.max(0, at) + step];
              if (!to) return;
              pickPattern(to);
              list.current?.querySelector<HTMLElement>(`[data-pattern="${to}"]`)?.focus();
            }}
          >
            {PATTERNS.map((p, i) => (
              <button
                key={p}
                type="button"
                role="radio"
                aria-checked={shown.pattern === p}
                tabIndex={shown.pattern === p || (i === 0 && shown.pattern === 'none') ? 0 : -1}
                data-pattern={p}
                data-testid={`format-cells-pattern-${p}`}
                aria-label={t(`sheetDlg.fc.patterns.${p}`)}
                title={t(`sheetDlg.fc.patterns.${p}`)}
                className={styles.pattern}
                style={{ background: patternCss(p, p === 'solid' ? 'FFFFFF' : '', '') }}
                onClick={() => pickPattern(p)}
              />
            ))}
          </div>
        </div>
      </div>
      <div className={styles.last}>
        <DialogGroup title={t('sheetFc.sample')}>
          <Sample testId="format-cells-fill-sample">
            {fill && (
              <span
                style={{
                  position: 'absolute',
                  inset: 0,
                  background: fill.gradient
                    ? gradientCss(fill.gradient)
                    : patternCss(fill.pattern, fill.color, fill.patternColor),
                }}
              />
            )}
          </Sample>
        </DialogGroup>
      </div>
      {effects && (
        <FillEffects
          start={fill?.gradient ?? null}
          color={shown.color || 'FFFFFF'}
          onClose={() => setEffects(false)}
          onPick={(gradient) => {
            setEffects(false);
            onChange({ gradient });
          }}
        />
      )}
    </>
  );
}

const SHADINGS = [
  'horizontal',
  'vertical',
  'diagonalUp',
  'diagonalDown',
  'corner',
  'center',
] as const;
type Shading = (typeof SHADINGS)[number];
const DEGREES: Partial<Record<Shading, number>> = {
  horizontal: 90,
  vertical: 0,
  diagonalUp: 45,
  diagonalDown: 135,
};
const CORNERS: readonly CellGradient['inner'][] = [
  [0, 1, 0, 1],
  [1, 0, 0, 1],
  [0, 1, 1, 0],
  [1, 0, 1, 0],
];

/** The variants of a shading style with two colours. */
export function gradientVariants(shading: Shading, one: string, two: string): CellGradient[] {
  const none: CellGradient['inner'] = [0, 0, 0, 0];
  const ends: CellGradient['stops'] = [
    [0, one],
    [1, two],
  ];
  const degree = DEGREES[shading];
  if (degree !== undefined) {
    return [
      { path: false, degree, inner: none, stops: ends },
      { path: false, degree: degree + 180, inner: none, stops: ends },
      {
        path: false,
        degree,
        inner: none,
        stops: [
          [0, one],
          [0.5, two],
          [1, one],
        ],
      },
    ];
  }
  const inner = shading === 'corner' ? CORNERS : [[0.5, 0.5, 0.5, 0.5] as CellGradient['inner']];
  return inner.map((i) => ({ path: true, degree: 0, inner: i, stops: ends }));
}

const sameGradient = (a: CellGradient, b: CellGradient) => JSON.stringify(a) === JSON.stringify(b);

/** Two-colour gradients of a cell. */
export function FillEffects({
  start,
  color,
  onClose,
  onPick,
}: {
  start: CellGradient | null;
  color: string;
  onClose: () => void;
  onPick: (g: CellGradient) => void;
}) {
  const { t } = useTranslation();
  const group = useId();
  const [one, setOne] = useState(start?.stops[0]?.[1] ?? 'FFFFFF');
  const [two, setTwo] = useState(start?.stops[1]?.[1] ?? (color === 'FFFFFF' ? '4472C4' : color));
  const [found] = useState(() => {
    for (const s of SHADINGS) {
      const at = start
        ? gradientVariants(s, one, two).findIndex((g) => sameGradient(g, start))
        : -1;
      if (at >= 0) return { shading: s, variant: at };
    }
    return { shading: 'horizontal' as Shading, variant: 0 };
  });
  const [shading, setShading] = useState<Shading>(found.shading);
  const [variant, setVariant] = useState(found.variant);
  const variants = gradientVariants(shading, one, two);
  const chosen = variants[variant] ?? variants[0]!;
  return (
    <Dialog
      open
      dense
      width={420}
      title={t('sheetDlg.fc.effectsTitle')}
      testId="fill-effects"
      onOpenChange={(o) => !o && onClose()}
      footer={
        <DialogButtons
          testId="fill-effects-ok"
          onOk={() => onPick(chosen)}
          onCancel={onClose}
          ok={t('sheetDlg.ok')}
          cancel={t('sheetDlg.cancel')}
        />
      }
    >
      <DialogGroup title={t('sheetDlg.fc.colors')}>
        <div className={styles.columns}>
          <DialogField text={t('sheetDlg.fc.color1')} above>
            <SheetColorDrop
              value={one}
              onChange={(c) => setOne(c ?? 'FFFFFF')}
              testId="fill-effects-color1"
              label={t('sheetDlg.fc.color1').replace('&', '')}
            />
          </DialogField>
          <DialogField text={t('sheetDlg.fc.color2')} above>
            <SheetColorDrop
              value={two}
              onChange={(c) => setTwo(c ?? 'FFFFFF')}
              testId="fill-effects-color2"
              label={t('sheetDlg.fc.color2').replace('&', '')}
            />
          </DialogField>
        </div>
      </DialogGroup>
      <div className={styles.columns}>
        <DialogGroup title={t('sheetDlg.fc.shading')}>
          {SHADINGS.map((s) => (
            <DialogField key={s} text={t(`sheetDlg.fc.shadings.${s}`)} reverse>
              <input
                type="radio"
                name={group}
                data-testid={`fill-effects-${s}`}
                checked={shading === s}
                onChange={() => {
                  setShading(s);
                  setVariant(0);
                }}
              />
            </DialogField>
          ))}
        </DialogGroup>
        <DialogGroup title={t('sheetDlg.fc.variants')}>
          <div className={styles.variants} role="radiogroup" aria-label={t('sheetDlg.fc.variants')}>
            {variants.map((g, i) => (
              <button
                key={i}
                type="button"
                role="radio"
                aria-checked={i === variant}
                aria-label={t('sheetDlg.fc.variant', { n: i + 1 })}
                className={styles.variant}
                data-testid={`fill-effects-variant-${i}`}
                style={{ background: gradientCss(g) }}
                onClick={() => setVariant(i)}
              />
            ))}
          </div>
        </DialogGroup>
        <div className={styles.grow}>
          <DialogGroup title={t('sheetFc.sample')}>
            <Sample>
              <span style={{ position: 'absolute', inset: 0, background: gradientCss(chosen) }} />
            </Sample>
          </DialogGroup>
        </div>
      </div>
    </Dialog>
  );
}
