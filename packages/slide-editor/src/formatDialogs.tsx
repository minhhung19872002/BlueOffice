/**
 * What the arrows in the corners of Home › Paragraph and Drawing open, and Replace Fonts:
 * indents and spacing as numbers; fill, outline, size and position of a shape as numbers; one
 * typeface for another in the whole deck.
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  SlideAlign,
  SlideCommand,
  SlideEditResult,
  SlideFormatState,
  SlideShapeBox,
  SlideShapeFormat,
  SlideTextFormat,
} from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useState, type ReactNode } from 'react';
import styles from './officeFeel.module.css';

type Run = (cmd: SlideCommand) => Promise<SlideEditResult | null>;

const CM = 72 / 2.54;
const round = (v: number, digits = 2) => Number(v.toFixed(digits));

// ------------------------------------------------------------------- Paragraph

export interface ParagraphChoice {
  align: SlideAlign;
  /** Points. */
  beforeText: number;
  special: 'none' | 'firstLine' | 'hanging';
  /** Of the first line or of the others, points. */
  by: number;
  spaceBefore: number;
  spaceAfter: number;
  /** Lines (a multiple) or exactly so many points. */
  spacing: 'multiple' | 'exactly';
  at: number;
}

/** The dialog's starting values from the format state of the selection. */
export function paragraphChoiceOf(f: SlideFormatState | undefined): ParagraphChoice {
  const p = f?.paragraph;
  const first = p?.firstLine ?? 0;
  const exact = p?.lineExact ?? null;
  return {
    align: f?.align ?? 'left',
    beforeText: p?.beforeText ?? 0,
    special: first > 0 ? 'firstLine' : first < 0 ? 'hanging' : 'none',
    by: Math.abs(first),
    spaceBefore: p?.spaceBefore ?? 0,
    spaceAfter: p?.spaceAfter ?? 0,
    spacing: exact === null ? 'multiple' : 'exactly',
    at: exact ?? f?.lineSpacing ?? 1,
  };
}

/** The formats to apply for what the dialog changed. */
export function paragraphChanges(
  from: ParagraphChoice,
  to: ParagraphChoice,
  f: SlideFormatState | undefined,
): SlideTextFormat[] {
  const out: SlideTextFormat[] = [];
  if (to.align !== from.align) out.push({ kind: 'align', align: to.align });
  const spacing = to.spacing !== from.spacing || to.at !== from.at;
  const others = (['beforeText', 'special', 'by', 'spaceBefore', 'spaceAfter'] as const).some(
    (k) => to[k] !== from[k],
  );
  if (others || (spacing && to.spacing === 'exactly')) {
    const firstLine = to.special === 'none' ? 0 : to.special === 'hanging' ? -to.by : to.by;
    // Spacing given in percent of the font size stays unless a number was typed over it.
    const keep = (k: 'spaceBefore' | 'spaceAfter') =>
      to[k] === from[k] && f?.paragraph?.[k] === null ? null : to[k];
    out.push({
      kind: 'paragraph',
      values: {
        beforeText: to.beforeText,
        firstLine,
        spaceBefore: keep('spaceBefore'),
        spaceAfter: keep('spaceAfter'),
        lineExact: to.spacing === 'exactly' ? to.at : null,
      },
    });
  }
  if (spacing && to.spacing === 'multiple') out.push({ kind: 'lineSpacing', value: to.at });
  return out;
}

/** A number in the unit shown, committed when it is a valid one. */
function NumberField({
  id,
  label,
  value,
  min,
  max,
  step,
  disabled,
  onChange,
}: {
  id: string;
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  disabled?: boolean;
  onChange: (v: number) => void;
}) {
  return (
    <label>
      {label}
      <input
        // Remounted when the value changes elsewhere (a drag, undo).
        key={value}
        type="number"
        data-testid={id}
        min={min}
        max={max}
        step={step}
        disabled={disabled}
        defaultValue={value}
        onBlur={(e) => {
          const v = e.currentTarget.valueAsNumber;
          if (Number.isFinite(v) && v >= min && v <= max) {
            if (v !== value) onChange(v);
          } else e.currentTarget.value = String(value);
        }}
        onKeyDown={(e) => {
          if (e.key === 'Enter') e.currentTarget.blur();
        }}
      />
    </label>
  );
}

/** Home › Paragraph ⤡: alignment, indents, spacing. */
export function ParagraphDialog({
  format,
  onApply,
  onClose,
}: {
  format: SlideFormatState | undefined;
  onApply: (changes: SlideTextFormat[]) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [from] = useState(() => paragraphChoiceOf(format));
  const [v, setV] = useState(from);
  const set = (p: Partial<ParagraphChoice>) => setV((x) => ({ ...x, ...p }));
  const cm = (id: 'beforeText' | 'by', label: string, disabled = false) => (
    <NumberField
      id={`paragraph-${id}`}
      label={label}
      value={round(v[id] / CM)}
      min={0}
      max={100}
      step={0.1}
      disabled={disabled}
      onChange={(x) => set({ [id]: x * CM })}
    />
  );
  const pt = (id: 'spaceBefore' | 'spaceAfter', label: string) => (
    <NumberField
      id={`paragraph-${id}`}
      label={label}
      value={round(v[id])}
      min={0}
      max={1584}
      step={1}
      onChange={(x) => set({ [id]: x })}
    />
  );
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('slideFormat.paragraph')}
      testId="paragraph-dialog"
      width={420}
      footer={
        <>
          <button
            type="button"
            data-testid="paragraph-ok"
            onClick={() => onApply(paragraphChanges(from, v, format))}
          >
            {t('slideFeel.ok')}
          </button>
          <button type="button" onClick={onClose}>
            {t('slideFeel.cancel')}
          </button>
        </>
      }
    >
      <div className={styles.form}>
        <label>
          {t('slideFormat.alignment')}
          <select
            data-testid="paragraph-align"
            value={v.align}
            onChange={(e) => set({ align: e.target.value as SlideAlign })}
          >
            <option value="left">{t('slideEditor.alignLeft')}</option>
            <option value="center">{t('slideEditor.alignCenter')}</option>
            <option value="right">{t('slideEditor.alignRight')}</option>
            <option value="justify">{t('commands.format.justify')}</option>
          </select>
        </label>
        {cm('beforeText', t('slideFormat.beforeText'))}
        <label>
          {t('slideFormat.special')}
          <select
            data-testid="paragraph-special"
            value={v.special}
            onChange={(e) => {
              const special = e.target.value as ParagraphChoice['special'];
              set({ special, by: special === 'none' ? 0 : v.by || 1.27 * CM });
            }}
          >
            <option value="none">{t('slideFormat.none')}</option>
            <option value="firstLine">{t('slideFormat.firstLine')}</option>
            <option value="hanging">{t('slideFormat.hanging')}</option>
          </select>
        </label>
        {cm('by', t('slideFormat.by'), v.special === 'none')}
        {pt('spaceBefore', t('slideFormat.spaceBefore'))}
        {pt('spaceAfter', t('slideFormat.spaceAfter'))}
        <label>
          {t('slideFormat.lineSpacing')}
          <select
            data-testid="paragraph-spacing"
            value={v.spacing}
            onChange={(e) => {
              const spacing = e.target.value as ParagraphChoice['spacing'];
              set({
                spacing,
                at: spacing === 'exactly' ? round((format?.size ?? 18) * 1.2, 1) : 1,
              });
            }}
          >
            <option value="multiple">{t('slideFormat.multiple')}</option>
            <option value="exactly">{t('slideFormat.exactly')}</option>
          </select>
        </label>
        <NumberField
          id="paragraph-at"
          label={t('slideFormat.at')}
          value={round(v.at)}
          min={v.spacing === 'exactly' ? 1 : 0.1}
          max={v.spacing === 'exactly' ? 1584 : 9.99}
          step={v.spacing === 'exactly' ? 1 : 0.1}
          onChange={(at) => set({ at })}
        />
      </div>
    </Dialog>
  );
}

// --------------------------------------------------------------- Replace Fonts

/** Home › Replace ▾ Replace Fonts. */
export function ReplaceFontsDialog({
  fonts,
  current,
  query,
  onReplace,
  onClose,
}: {
  /** Typefaces that can be chosen. */
  fonts: readonly string[];
  /** Font of the selection, offered first. */
  current: string | null;
  query: Run;
  onReplace: (from: string, to: string) => Promise<unknown>;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const [used, setUsed] = useState<string[]>([]);
  const [from, setFrom] = useState('');
  const [to, setTo] = useState(fonts[0] ?? '');
  // Asked again after each replacement (the dialog stays open for the next one).
  const [round, setRound] = useState(0);
  useEffect(() => {
    let live = true;
    void query({ cmd: 'fontsUsed' }).then((r) => {
      const list = r?.fontsUsed;
      if (!live || !list) return;
      setUsed(list);
      setFrom((f) =>
        list.includes(f) ? f : current && list.includes(current) ? current : (list[0] ?? ''),
      );
    });
    return () => {
      live = false;
    };
  }, [query, current, round]);
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('slideFormat.replaceFonts')}
      testId="replace-fonts"
      width={380}
      footer={
        <>
          <button
            type="button"
            data-testid="replace-fonts-ok"
            disabled={!from || !to || from === to}
            onClick={() => void onReplace(from, to).then(() => setRound((n) => n + 1))}
          >
            {t('slideFormat.replace')}
          </button>
          <button type="button" onClick={onClose}>
            {t('slideFormat.close')}
          </button>
        </>
      }
    >
      <div className={styles.form}>
        <label>
          {t('slideFormat.replaceFrom')}
          <select
            data-testid="replace-fonts-from"
            value={from}
            onChange={(e) => setFrom(e.target.value)}
          >
            {used.map((f) => (
              <option key={f}>{f}</option>
            ))}
          </select>
        </label>
        <label>
          {t('slideFormat.replaceTo')}
          <select data-testid="replace-fonts-to" value={to} onChange={(e) => setTo(e.target.value)}>
            {fonts.map((f) => (
              <option key={f}>{f}</option>
            ))}
          </select>
        </label>
      </div>
    </Dialog>
  );
}

// ---------------------------------------------------------------- Format Shape

const Section = ({ title, children }: { title: string; children: ReactNode }) => (
  <fieldset className={styles.paneSection}>
    <legend>{title}</legend>
    <div className={styles.form}>{children}</div>
  </fieldset>
);

/** Home › Drawing ⤡: the Format Shape pane of the selected shape. */
export function FormatShapePane({
  edit,
  query,
  run,
}: {
  /** Asked again whenever the engine answers an edit. */
  edit: SlideEditResult | null;
  query: Run;
  run: (cmd: SlideCommand) => void;
}) {
  const { t } = useTranslation();
  const [f, setF] = useState<SlideShapeFormat | null>(null);
  const one = edit?.selection.length === 1;
  useEffect(() => {
    let live = true;
    const ask = one
      ? query({ cmd: 'shapeFormat' }).then((r) => r?.shapeFormat ?? null)
      : Promise.resolve(null);
    void ask.then((x) => live && setF(x));
    return () => {
      live = false;
    };
  }, [query, edit, one]);
  if (!f) return <p className={styles.paneHint}>{t('slideFormat.selectOne')}</p>;
  const box = (patch: Partial<SlideShapeBox>) =>
    run({ cmd: 'setShapeBox', box: { ...f.box, ...patch } });
  const cm = (k: 'x' | 'y' | 'w' | 'h', label: string) => (
    <NumberField
      id={`format-${k}`}
      label={label}
      value={round(f.box[k] / CM)}
      min={k === 'x' || k === 'y' ? -300 : 0}
      max={300}
      step={0.1}
      onChange={(v) => box({ [k]: v * CM })}
    />
  );
  const paint = (
    id: 'fill' | 'line',
    kind: SlideShapeFormat['fill'],
    color: string | null,
    set: (color: string | null) => void,
  ) => (
    <>
      <label>
        {t(`slideFormat.${id}Kind`)}
        <select
          data-testid={`format-${id}`}
          value={kind}
          onChange={(e) => set(e.target.value === 'none' ? null : (color ?? '4472C4'))}
        >
          <option value="none">
            {t(id === 'fill' ? 'slideFormat.noFill' : 'slideFormat.noLine')}
          </option>
          <option value="solid">{t('slideFormat.solid')}</option>
          {kind === 'other' && <option value="other">{t('slideFormat.other')}</option>}
        </select>
      </label>
      {kind === 'solid' && (
        <label>
          {t('slideFormat.color')}
          <input
            type="color"
            data-testid={`format-${id}-color`}
            key={color}
            defaultValue={`#${(color ?? '000000').toLowerCase()}`}
            // One undo step per choice, not per shade passed over in the picker.
            onBlur={(e) => {
              const hex = e.currentTarget.value.slice(1).toUpperCase();
              if (hex !== color) set(hex);
            }}
          />
        </label>
      )}
    </>
  );
  return (
    <div className={styles.pane} data-testid="format-shape">
      {f.fillable && (
        <Section title={t('slideFormat.fill')}>
          {paint('fill', f.fill, f.fillColor, (color) => run({ cmd: 'setFill', color }))}
        </Section>
      )}
      {f.lineable && (
        <Section title={t('slideFormat.line')}>
          {paint('line', f.line, f.lineColor, (color) => run({ cmd: 'setLine', color }))}
          {f.line === 'solid' && (
            <NumberField
              id="format-width"
              label={t('slideFormat.width')}
              value={round(f.lineWidth)}
              min={0}
              max={1584}
              step={0.25}
              onChange={(width) => run({ cmd: 'setLine', color: f.lineColor, width })}
            />
          )}
        </Section>
      )}
      <Section title={t('slideFormat.size')}>
        {cm('h', t('slideFormat.h'))}
        {cm('w', t('slideFormat.w'))}
        <NumberField
          id="format-rot"
          label={t('slideFormat.rot')}
          value={round(f.box.rot, 1)}
          min={-360}
          max={360}
          step={1}
          onChange={(rot) => box({ rot })}
        />
      </Section>
      <Section title={t('slideFormat.position')}>
        {cm('x', t('slideFormat.x'))}
        {cm('y', t('slideFormat.y'))}
      </Section>
    </div>
  );
}
