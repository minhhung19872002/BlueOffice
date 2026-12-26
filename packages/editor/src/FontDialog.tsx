/**
 * Home › Font launcher (Ctrl+D): font, style, size, colour, underline and effects, and the
 * Advanced page with spacing and OpenType features (ECMA-376 Part 1, §17.3.2 rPr). Only what
 * the person changes is sent, as one undo step.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { CharAdvanced, EditCommand, FontChoice, FormatState } from '@blueoffice/platform';
import {
  Dialog,
  DialogButton,
  DialogButtons,
  DialogCheck,
  DialogField,
  DialogGroup,
  DialogTabs,
  accelText,
  POINTS,
  Spin,
} from '@blueoffice/ui';
import { useEffect, useMemo, useState } from 'react';
import { previewTexts } from './docTranslate';
import { cssColor, textColorOf } from './DocColorPalette';
import { ColorDrop, sendSteps, type Run, type RunSteps } from './dialogControls';
import own from './dialogControls.module.css';
import { FONT_SIZES } from './FontControls';
import { advancedPatch, FontEffectsDialog, PLAIN } from './FontEffectsDialog';

/** Underline styles in the order of the list (§17.18.99 ST_Underline). */
export const ALL_UNDERLINES = [
  'words',
  'single',
  'double',
  'thick',
  'dotted',
  'dottedHeavy',
  'dash',
  'dashedHeavy',
  'dashLong',
  'dashLongHeavy',
  'dotDash',
  'dashDotHeavy',
  'dotDotDash',
  'dashDotDotHeavy',
  'wave',
  'wavyHeavy',
  'wavyDouble',
] as const;

/** What the dialog holds. */
export interface FontForm {
  font: string;
  /** Half-points; null when the selection has several sizes. */
  size: number | null;
  bold: boolean;
  italic: boolean;
  color: string | null;
  strike: boolean;
  superscript: boolean;
  subscript: boolean;
  adv: CharAdvanced;
}

export function fontForm(f: FormatState | null | undefined): FontForm {
  return {
    font: f?.themeFont ?? f?.font ?? '',
    size: f?.sizeHalfPoints ?? null,
    bold: !!f?.bold,
    italic: !!f?.italic,
    color: textColorOf(f),
    strike: !!f?.strike,
    superscript: !!f?.superscript,
    subscript: !!f?.subscript,
    adv: { ...PLAIN, ...(f?.advanced ?? {}) },
  };
}

/** The commands that turn `from` into `to`. */
export function fontCommands(from: FontForm, to: FontForm): EditCommand[] {
  const out: EditCommand[] = [];
  const add = (format: Extract<EditCommand, { cmd: 'formatText' }>['format']) =>
    out.push({ cmd: 'formatText', format });
  if (to.font && to.font !== from.font) add({ kind: 'font', name: to.font });
  if (to.size && to.size !== from.size) add({ kind: 'size', halfPoints: to.size });
  if (to.color !== from.color) add({ kind: 'color', hex: to.color });
  for (const k of ['bold', 'italic', 'strike'] as const) {
    if (to[k] !== from[k]) add({ kind: k });
  }
  // Raised and lowered text take each other's place.
  if (to.superscript !== from.superscript || to.subscript !== from.subscript) {
    if (to.superscript) add({ kind: 'superscript' });
    else if (to.subscript) add({ kind: 'subscript' });
    else add({ kind: from.superscript ? 'superscript' : 'subscript' });
  }
  for (const k of ['smallCaps', 'allCaps'] as const) {
    if (to.adv[k] !== from.adv[k]) add({ kind: k });
  }
  const patch = advancedPatch(from.adv, {
    ...to.adv,
    smallCaps: from.adv.smallCaps,
    allCaps: from.adv.allCaps,
  });
  if (Object.keys(patch).length > 0) add({ kind: 'advanced', patch });
  return out;
}

const SCALES = [200, 150, 100, 90, 80, 66, 50, 33];
const LIGATURES = ['', 'standard', 'standardContextual', 'historicalDiscretional', 'all'];
const NUM_SPACINGS = ['', 'proportional', 'tabular'];
const NUM_FORMS = ['', 'lining', 'oldStyle'];
/** Half-points shown as points. */
const HALF_POINTS = { suffix: ' pt', per: 2, step: 1 };
const SPACING_POINTS = { ...POINTS, step: 0.1 };
type Tab = 'font' | 'advanced';

/** A box to type in with the list of its choices under it. */
function Combo({
  label,
  value,
  options,
  onChange,
  testId,
  width,
  autoFocus,
}: {
  label: string;
  value: string;
  options: readonly string[];
  onChange: (v: string) => void;
  testId: string;
  width: number;
  autoFocus?: boolean;
}) {
  const lower = value.toLowerCase();
  const picked = options.find((o) => o.toLowerCase() === lower);
  return (
    <DialogField text={label} above>
      <span className={own.combo} style={{ width }}>
        <input
          type="text"
          data-testid={testId}
          data-autofocus={autoFocus || undefined}
          autoComplete="off"
          spellCheck={false}
          value={value}
          onChange={(e) => onChange(e.target.value)}
          onKeyDown={(e) => {
            const step = e.key === 'ArrowDown' ? 1 : e.key === 'ArrowUp' ? -1 : 0;
            if (!step) return;
            e.preventDefault();
            const at = picked === undefined ? -1 : options.indexOf(picked);
            const next = options[Math.max(0, at + step)];
            if (next !== undefined) onChange(next);
          }}
        />
        <select
          size={5}
          tabIndex={-1}
          aria-label={accelText(label)}
          data-testid={`${testId}-list`}
          value={picked ?? ''}
          onChange={(e) => onChange(e.target.value)}
        >
          {options.map((o) => (
            <option key={o} value={o}>
              {o}
            </option>
          ))}
        </select>
      </span>
    </DialogField>
  );
}

export function FontDialog({
  run,
  steps,
  fonts,
  onClose,
  onSetDefault,
}: {
  run: Run;
  steps?: RunSteps;
  fonts: FontChoice[];
  onClose: () => void;
  /** Set As Default: the font and size of the dialog become the document's defaults. */
  onSetDefault?: (font: string, halfPoints: number | null) => void;
}) {
  const { t } = useTranslation();
  const [initial, setInitial] = useState<FontForm | null>(null);
  const [v, setV] = useState<FontForm | null>(null);
  const [tab, setTab] = useState<Tab>('font');
  const [effects, setEffects] = useState(false);
  const [sizeText, setSizeText] = useState('');
  const [sample, setSample] = useState('');
  /** Families of the theme's fonts. */
  const [theme, setTheme] = useState<Record<string, string | undefined>>({});
  useEffect(() => {
    let live = true;
    void run({ cmd: 'state' }).then((r) => {
      if (!live) return;
      const f = fontForm(r?.format);
      setInitial(f);
      setV(f);
      setSizeText(f.size ? String(f.size / 2) : '');
    });
    void previewTexts(run).then((x) => live && setSample(x.selected));
    void run({ cmd: 'design' }).then((r) => {
      const d = r?.design;
      if (live && d) setTheme({ '+Body': d.bodyFont, '+Headings': d.headingFont });
    });
    return () => {
      live = false;
    };
  }, [run]);
  const names = useMemo(() => ['+Body', '+Headings', ...fonts.map((f) => f.name)], [fonts]);
  if (!initial || !v) return null;
  const set = (p: Partial<FontForm>) => setV((s) => (s ? { ...s, ...p } : s));
  const adv = (p: Partial<CharAdvanced>) =>
    setV((s) => (s ? { ...s, adv: { ...s.adv, ...p } } : s));
  const a = v.adv;

  const STYLES = [
    [t('dlg.font.regular'), false, false],
    [t('dlg.font.italic'), false, true],
    [t('dlg.font.bold'), true, false],
    [t('dlg.font.boldItalic'), true, true],
  ] as const;
  const styleName = STYLES.find(([, b, i]) => b === v.bold && i === v.italic)![0];

  if (effects) {
    return (
      <FontEffectsDialog
        run={run}
        value={a}
        onValue={(next) => adv(next)}
        onClose={() => setEffects(false)}
      />
    );
  }

  const apply = () => {
    onClose();
    void sendSteps(run, steps, fontCommands(initial, v));
  };
  const deco = [
    a.underline ? 'underline' : '',
    v.strike || a.doubleStrike ? 'line-through' : '',
  ].join(' ');
  const family = theme[v.font] ?? v.font;
  const known = fonts.find((f) => f.name.toLowerCase() === family.toLowerCase());
  const note =
    v.font === '+Body'
      ? t('dlg.font.noteBody')
      : v.font === '+Headings'
        ? t('dlg.font.noteHeadings')
        : known?.substitute && known.substitute !== known.name
          ? t('dlg.font.noteSubstitute', { name: known.substitute })
          : t('dlg.font.noteFont');
  const preview = (
    <DialogGroup title={t('dlg.preview')}>
      <div className={own.sample} data-testid="font-preview">
        <span
          style={{
            fontFamily: `"${family}", "${known?.substitute ?? family}"`,
            fontSize: `${Math.min(26, (v.size ?? 22) / 2)}pt`,
            fontWeight: v.bold ? 700 : 400,
            fontStyle: v.italic ? 'italic' : 'normal',
            color: cssColor(v.color, '#000'),
            fontVariant: a.smallCaps ? 'small-caps' : 'normal',
            textTransform: a.allCaps ? 'uppercase' : 'none',
            textDecorationLine: deco.trim() || 'none',
            textDecorationColor: a.underlineColor ? cssColor(a.underlineColor) : undefined,
            letterSpacing: `${a.spacing / 20}pt`,
            verticalAlign: v.superscript ? 'super' : v.subscript ? 'sub' : 'baseline',
            transform: a.scale === 100 ? undefined : `scaleX(${a.scale / 100})`,
          }}
        >
          {(sample || t('dlg.sampleText')).slice(0, 80)}
        </span>
      </div>
      {v.font && (
        <span className={own.note} data-testid="font-note">
          {note}
        </span>
      )}
    </DialogGroup>
  );
  const check = (text: string, id: string, checked: boolean, onChange: (on: boolean) => void) => (
    <DialogCheck text={t(text)} testId={id} checked={checked} onChange={onChange} />
  );

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('dlg.font.title')}
      testId="font-effects-dialog"
      width={480}
      dense
      footer={
        <DialogButtons
          testId="font-effects-ok"
          onOk={apply}
          onCancel={onClose}
          ok={t('dlg.ok')}
          cancel={t('dlg.cancel')}
        >
          {onSetDefault && (
            <DialogButton
              text={t('dlg.setDefault')}
              testId="font-effects-set-default"
              onClick={() => onSetDefault(v.font, v.size)}
            />
          )}
          <DialogButton
            text={t('dlg.font.textEffects')}
            testId="font-text-effects"
            onClick={() => setEffects(true)}
          />
        </DialogButtons>
      }
    >
      <DialogTabs
        label={t('dlg.font.title')}
        testId="font-effects-tab"
        value={tab}
        onChange={setTab}
        tabs={[
          { id: 'font', label: t('dlg.font.tab') },
          { id: 'advanced', label: t('dlg.font.advanced') },
        ]}
      />
      {tab === 'font' ? (
        <div role="tabpanel" className={own.page} style={{ minHeight: 402 }}>
          <div className={own.columns} style={{ gap: 11, paddingLeft: 20 }}>
            <Combo
              label={t('dlg.font.font')}
              testId="font-name"
              width={194}
              value={v.font}
              options={names}
              onChange={(font) => set({ font })}
              autoFocus
            />
            <Combo
              label={t('dlg.font.style')}
              testId="font-style"
              width={81}
              value={styleName}
              options={STYLES.map(([n]) => n)}
              onChange={(n) => {
                const s = STYLES.find(([name]) => name.toLowerCase() === n.toLowerCase());
                if (s) set({ bold: s[1], italic: s[2] });
              }}
            />
            <Combo
              label={t('dlg.font.size')}
              testId="font-points"
              width={72}
              value={sizeText}
              options={FONT_SIZES.map(String)}
              onChange={(s) => {
                setSizeText(s);
                const n = Number(s.replace(',', '.'));
                if (n >= 1 && n <= 1638) set({ size: Math.round(n * 2) });
              }}
            />
          </div>
          <div className={own.columns} style={{ gap: 11, paddingLeft: 20 }}>
            <DialogField text={t('dlg.font.color')} above>
              <span style={{ width: 116, display: 'flex' }}>
                <ColorDrop
                  testId="font-dialog-color"
                  label={accelText(t('dlg.font.color'))}
                  value={v.color}
                  onChange={(color) => set({ color })}
                />
              </span>
            </DialogField>
            <DialogField text={t('dlg.font.underline')} above>
              <select
                data-testid="font-underline"
                style={{ width: 116 }}
                value={a.underline}
                onChange={(e) => adv({ underline: e.target.value })}
              >
                <option value="">{t('dlg.none')}</option>
                {ALL_UNDERLINES.map((u) => (
                  <option key={u} value={u}>
                    {t(`dlg.font.underlines.${u}`)}
                  </option>
                ))}
              </select>
            </DialogField>
            <DialogField text={t('dlg.font.underlineColor')} above>
              <span style={{ width: 116, display: 'flex' }}>
                <ColorDrop
                  testId="font-underline-color"
                  label={accelText(t('dlg.font.underlineColor'))}
                  value={a.underlineColor}
                  disabled={!a.underline}
                  onChange={(underlineColor) => adv({ underlineColor })}
                />
              </span>
            </DialogField>
          </div>
          <DialogGroup title={t('dlg.font.effects')}>
            <div className={own.columns}>
              <div className={own.stack} style={{ width: 220, gap: 0 }}>
                {check('dlg.font.strike', 'font-strike', v.strike, (strike) => {
                  set({ strike });
                  if (strike) adv({ doubleStrike: false });
                })}
                {check('dlg.font.doubleStrike', 'font-double-strike', a.doubleStrike, (on) => {
                  adv({ doubleStrike: on });
                  if (on) set({ strike: false });
                })}
                {check('dlg.font.superscript', 'font-superscript', v.superscript, (on) =>
                  set({ superscript: on, subscript: on ? false : v.subscript }),
                )}
                {check('dlg.font.subscript', 'font-subscript', v.subscript, (on) =>
                  set({ subscript: on, superscript: on ? false : v.superscript }),
                )}
              </div>
              <div className={own.stack} style={{ gap: 0 }}>
                {check('dlg.font.smallCaps', 'font-small-caps', a.smallCaps, (on) =>
                  adv({ smallCaps: on, ...(on ? { allCaps: false } : {}) }),
                )}
                {check('dlg.font.allCaps', 'font-all-caps', a.allCaps, (on) =>
                  adv({ allCaps: on, ...(on ? { smallCaps: false } : {}) }),
                )}
                {check('dlg.font.hidden', 'fx-hidden', a.hidden, (hidden) => adv({ hidden }))}
              </div>
            </div>
          </DialogGroup>
          {preview}
        </div>
      ) : (
        <div role="tabpanel" className={own.page} style={{ minHeight: 402 }}>
          <DialogGroup title={t('dlg.font.charSpacing')}>
            <DialogField text={t('dlg.font.scale')} width={80}>
              <select
                data-testid="fx-scale"
                style={{ flex: 'none', width: 120 }}
                value={a.scale}
                onChange={(e) => adv({ scale: Number(e.target.value) })}
              >
                {(SCALES.includes(a.scale) ? SCALES : [a.scale, ...SCALES]).map((s) => (
                  <option key={s} value={s}>
                    {`${s}%`}
                  </option>
                ))}
              </select>
            </DialogField>
            {(
              [
                ['spacing', ['normal', 'expanded', 'condensed'], SPACING_POINTS, 20, 31680],
                ['position', ['normal', 'raised', 'lowered'], HALF_POINTS, 6, 3168],
              ] as const
            ).map(([k, kinds, unit, start, max]) => (
              <div key={k} className={own.columns}>
                <DialogField text={t(`dlg.font.${k}`)} width={80}>
                  <select
                    data-testid={`fx-${k}-kind`}
                    style={{ flex: 'none', width: 120 }}
                    value={kinds[a[k] > 0 ? 1 : a[k] < 0 ? 2 : 0]}
                    onChange={(e) => {
                      const i = (kinds as readonly string[]).indexOf(e.target.value);
                      const by = Math.abs(a[k]) || start;
                      adv({ [k]: i === 0 ? 0 : i === 1 ? by : -by });
                    }}
                  >
                    {kinds.map((o) => (
                      <option key={o} value={o}>
                        {t(`dlg.font.kinds.${o}`)}
                      </option>
                    ))}
                  </select>
                </DialogField>
                <DialogField text={t(`dlg.font.${k}By`)}>
                  <Spin
                    testId={`fx-${k}`}
                    unit={unit}
                    max={max}
                    value={a[k] === 0 ? null : Math.abs(a[k])}
                    // A number in the box of normal text expands or raises it.
                    onChange={(n) => adv({ [k]: a[k] < 0 ? -n : n })}
                  />
                </DialogField>
              </div>
            ))}
            <div className={own.columns} style={{ gap: 8 }}>
              <DialogCheck
                text={t('dlg.font.kerning')}
                testId="fx-kerning"
                checked={a.kern !== null}
                onChange={(on) => adv({ kern: on ? (v.size ?? 22) : null })}
              />
              <Spin
                testId="fx-kern"
                label={accelText(t('dlg.font.kerning'))}
                unit={HALF_POINTS}
                min={2}
                max={3276}
                disabled={a.kern === null}
                value={a.kern}
                onChange={(kern) => adv({ kern })}
              />
              <span style={{ alignSelf: 'center' }}>{t('dlg.font.pointsAbove')}</span>
            </div>
          </DialogGroup>
          <DialogGroup title={t('dlg.font.openType')}>
            {(
              [
                ['ligatures', LIGATURES],
                ['numSpacing', NUM_SPACINGS],
                ['numForm', NUM_FORMS],
              ] as const
            ).map(([k, options]) => (
              <DialogField key={k} text={t(`dlg.font.${k}`)} width={110}>
                <select
                  data-testid={`fx-${k === 'ligatures' ? k : k === 'numForm' ? 'num-form' : 'num-spacing'}`}
                  style={{ flex: 'none', width: 220 }}
                  value={k === 'ligatures' && a[k] === 'none' ? '' : a[k]}
                  onChange={(e) => adv({ [k]: e.target.value })}
                >
                  {options.map((o) => (
                    <option key={o} value={o}>
                      {t(`dlg.font.${k}Kinds.${o || 'default'}`)}
                    </option>
                  ))}
                </select>
              </DialogField>
            ))}
            <DialogField text={t('dlg.font.stylisticSet')} width={110}>
              <select
                data-testid="fx-stylistic-set"
                style={{ flex: 'none', width: 220 }}
                value={a.stylisticSet}
                onChange={(e) => adv({ stylisticSet: Number(e.target.value) })}
              >
                {Array.from({ length: 21 }, (_, n) => (
                  <option key={n} value={n}>
                    {n === 0 ? t('dlg.font.numFormKinds.default') : n}
                  </option>
                ))}
              </select>
            </DialogField>
            <DialogCheck
              text={t('dlg.font.contextual')}
              testId="fx-contextual"
              checked={a.contextualAlternates}
              onChange={(contextualAlternates) => adv({ contextualAlternates })}
            />
          </DialogGroup>
          {preview}
        </div>
      )}
    </Dialog>
  );
}
