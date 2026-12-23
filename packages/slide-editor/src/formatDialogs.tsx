/**
 * The Paragraph dialog of Home › Paragraph ⤡ (indents and spacing as numbers) and Replace Fonts
 * (one typeface for another in the whole deck).
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  SlideAlign,
  SlideCommand,
  SlideEditResult,
  SlideFormatState,
  SlideTabs,
  SlideTextFormat,
} from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import { Choice, NumberField, lengthUnit, roundTo } from './format/fields';
import { TabsDialog } from './format/TabsDialog';
import styles from './officeFeel.module.css';

type Run = (cmd: SlideCommand) => Promise<SlideEditResult | null>;

/** Line spacings with a name of their own. */
const LINES = [
  ['single', 1],
  ['oneAndHalf', 1.5],
  ['double', 2],
] as const;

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
  const { t, i18n } = useTranslation();
  const unit = lengthUnit(i18n.language);
  const [from] = useState(() => paragraphChoiceOf(format));
  const [v, setV] = useState(from);
  // The stops chosen in the Tabs dialog, applied with the rest.
  const [tabs, setTabs] = useState<SlideTabs | null>(null);
  const [tabsOpen, setTabsOpen] = useState(false);
  const set = (p: Partial<ParagraphChoice>) => setV((x) => ({ ...x, ...p }));
  const lines = LINES.find(([, at]) => v.spacing === 'multiple' && at === v.at)?.[0] ?? v.spacing;
  const length = (id: 'beforeText' | 'by', label: string, disabled = false) => (
    <NumberField
      id={`paragraph-${id}`}
      label={label}
      value={disabled ? null : roundTo(v[id] / unit.per)}
      unit={unit.label}
      min={0}
      max={100}
      step={unit.step}
      disabled={disabled}
      onChange={(x) => set({ [id]: x * unit.per })}
    />
  );
  const points = (id: 'spaceBefore' | 'spaceAfter', label: string) => (
    <NumberField
      id={`paragraph-${id}`}
      label={label}
      value={roundTo(v[id])}
      unit="pt"
      min={0}
      max={1584}
      step={6}
      onChange={(x) => set({ [id]: x })}
    />
  );
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('slideFormat.paragraph')}
      testId="paragraph-dialog"
      width={640}
      footer={
        <>
          <button
            type="button"
            className={`${styles.dialogButton} ${styles.dialogStart}`}
            data-testid="paragraph-tabs"
            onClick={() => setTabsOpen(true)}
          >
            {t('slideFormat.tabs')}
          </button>
          <button
            type="button"
            className={styles.dialogButton}
            data-testid="paragraph-ok"
            onClick={() =>
              onApply([
                ...paragraphChanges(from, v, format),
                ...(tabs ? [{ kind: 'tabs' as const, values: tabs }] : []),
              ])
            }
          >
            {t('slideFeel.ok')}
          </button>
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('slideFeel.cancel')}
          </button>
        </>
      }
    >
      <div className={styles.paragraph}>
        <fieldset>
          <legend>{t('slideFormat.general')}</legend>
          <Choice
            id="paragraph-align"
            label={t('slideFormat.alignment')}
            value={v.align}
            options={[
              ['left', t('slideFormat.aligns.left')],
              ['center', t('slideFormat.aligns.center')],
              ['right', t('slideFormat.aligns.right')],
              ['justify', t('slideFormat.aligns.justify')],
              ['distribute', t('slideFormat.aligns.distribute')],
            ]}
            onChange={(align) => set({ align })}
          />
        </fieldset>
        <fieldset>
          <legend>{t('slideFormat.indentation')}</legend>
          {length('beforeText', t('slideFormat.beforeText'))}
          <Choice
            id="paragraph-special"
            label={t('slideFormat.special')}
            value={v.special}
            options={[
              ['none', t('slideFormat.none')],
              ['firstLine', t('slideFormat.firstLine')],
              ['hanging', t('slideFormat.hanging')],
            ]}
            onChange={(special) => set({ special, by: special === 'none' ? 0 : v.by || 36 })}
          />
          {length('by', t('slideFormat.by'), v.special === 'none')}
        </fieldset>
        <fieldset>
          <legend>{t('slideFormat.spacing')}</legend>
          {points('spaceBefore', t('slideFormat.spaceBefore'))}
          <Choice
            id="paragraph-spacing"
            label={t('slideFormat.lineSpacing')}
            value={lines}
            options={[
              ...LINES.map(([id]) => [id, t(`slideFormat.${id}`)] as const),
              ['exactly', t('slideFormat.exactly')],
              ['multiple', t('slideFormat.multiple')],
            ]}
            onChange={(choice) => {
              const fixed = LINES.find(([id]) => id === choice)?.[1];
              if (fixed !== undefined) set({ spacing: 'multiple', at: fixed });
              else if (choice === 'exactly')
                set({ spacing: 'exactly', at: roundTo((format?.size ?? 18) * 1.2, 1) });
              else set({ spacing: 'multiple', at: 3 });
            }}
          />
          <NumberField
            id="paragraph-at"
            label={t('slideFormat.at')}
            value={lines === 'exactly' || lines === 'multiple' ? roundTo(v.at) : null}
            unit={v.spacing === 'exactly' ? 'pt' : ''}
            min={v.spacing === 'exactly' ? 1 : 0.1}
            max={v.spacing === 'exactly' ? 1584 : 9.99}
            step={v.spacing === 'exactly' ? 1 : 0.1}
            disabled={lines !== 'exactly' && lines !== 'multiple'}
            onChange={(at) => set({ at })}
          />
          {points('spaceAfter', t('slideFormat.spaceAfter'))}
        </fieldset>
      </div>
      {tabsOpen && (
        <TabsDialog
          tabs={tabs ?? format?.tabs ?? { stops: [], every: 72 }}
          onApply={(x) => {
            setTabs(x);
            setTabsOpen(false);
          }}
          onClose={() => setTabsOpen(false)}
        />
      )}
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
      width={420}
    >
      <div className={styles.replaceFonts}>
        <div className={styles.replaceLists}>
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
            <select
              data-testid="replace-fonts-to"
              value={to}
              onChange={(e) => setTo(e.target.value)}
            >
              {fonts.map((f) => (
                <option key={f}>{f}</option>
              ))}
            </select>
          </label>
        </div>
        <div className={styles.replaceButtons}>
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
        </div>
      </div>
    </Dialog>
  );
}
