import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, FormatState, RevealItem } from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import styles from './Editor.module.css';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;

type Special = 'none' | 'firstLine' | 'hanging';
type Spacing = 'single' | '1.5' | 'double' | 'atLeast' | 'exactly' | 'multiple';
const FLAGS = [
  'widowControl',
  'keepNext',
  'keepLines',
  'pageBreakBefore',
  'suppressLineNumbers',
  'suppressAutoHyphens',
] as const;
type Flag = (typeof FLAGS)[number] | 'contextualSpacing' | 'mirrorIndents';

/** Twips per display unit: inches for en-US, centimetres otherwise (as the ruler). */
const lengthPer = (language: string) => (language === 'en-US' ? 1440 : 567);
const round2 = (n: number) => Math.round(n * 100) / 100;
const num = (s: string) => {
  const n = Number(s.replace(',', '.'));
  return Number.isFinite(n) ? n : 0;
};

/** The line spacing choice of the paragraph state (§17.3.1.33 spacing line / lineRule). */
function spacingOf(f: FormatState | null): { kind: Spacing; at: string } {
  const ls = f?.lineSpacing;
  if (!ls) return { kind: 'single', at: '1' };
  if (ls.rule === 'atLeast') return { kind: 'atLeast', at: String(round2(ls.value / 20)) };
  if (ls.rule === 'exact') return { kind: 'exactly', at: String(round2(ls.value / 20)) };
  if (ls.value === 240) return { kind: 'single', at: '1' };
  if (ls.value === 360) return { kind: '1.5', at: '1.5' };
  if (ls.value === 480) return { kind: 'double', at: '2' };
  return { kind: 'multiple', at: String(round2(ls.value / 240)) };
}

/** Paragraph values the dialog shows: outline level and the line / page break flags. */
export interface ParagraphCurrent {
  /** '1'–'9', or '10' for body text. */
  outline: string;
  flags: Partial<Record<Flag, boolean>>;
}

/**
 * The caret paragraph's outline level and flags from Reveal Formatting (values resolved
 * through the styles) and the Layout state (line numbers, hyphenation).
 */
export function paragraphCurrent(
  reveal: RevealItem[],
  layout?: { suppressLineNumbers?: boolean; suppressAutoHyphens?: boolean } | null,
): ParagraphCurrent {
  const para = new Map(reveal.filter((r) => r.group === 'paragraph').map((r) => [r.key, r.value]));
  const flags: Partial<Record<Flag, boolean>> = {};
  for (const k of ['widowControl', 'keepNext', 'keepLines', 'pageBreakBefore'] as const) {
    const v = para.get(k);
    if (v === 'true' || v === 'false') flags[k] = v === 'true';
  }
  if (layout?.suppressLineNumbers !== undefined) flags.suppressLineNumbers = layout.suppressLineNumbers;
  if (layout?.suppressAutoHyphens !== undefined) flags.suppressAutoHyphens = layout.suppressAutoHyphens;
  const level = Number(para.get('outlineLevel'));
  return {
    outline: Number.isInteger(level) && level >= 1 && level <= 9 ? String(level) : '10',
    flags,
  };
}

/**
 * Format › Paragraph (Home / Layout › Paragraph launcher): indents and spacing, line and
 * page breaks (ECMA-376 Part 1, §17.3.1 pPr). Only the settings the person changes are sent,
 * so a multi-paragraph selection keeps the rest of each paragraph's properties.
 */
export function ParagraphDialog({
  format,
  language,
  run,
  query,
  onTabs,
  onClose,
}: {
  format: FormatState | null;
  language: string;
  run: Run;
  /** Read-only engine queries (Reveal Formatting, Layout state) for the current values. */
  query?: Run;
  /** Tabs…: closes this dialog for the Tabs dialog (absent: no button). */
  onTabs?: () => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const per = lengthPer(language);
  const unit = language === 'en-US' ? '"' : ' cm';
  const len = (tw: number | undefined) => String(round2((tw ?? 0) / per));
  const first = format?.firstLine ?? 0;
  const initialSpacing = spacingOf(format);
  const [tab, setTab] = useState<'indents' | 'breaks'>('indents');
  const [align, setAlign] = useState<string>(
    format?.align === 'Center'
      ? 'center'
      : format?.align === 'Right'
        ? 'right'
        : format?.align === 'Justify'
          ? 'both'
          : 'left',
  );
  const [outline, setOutline] = useState('');
  const [left, setLeft] = useState(len(format?.indentLeft));
  const [right, setRight] = useState(len(format?.indentRight));
  const [special, setSpecial] = useState<Special>(
    first > 0 ? 'firstLine' : first < 0 ? 'hanging' : 'none',
  );
  const [by, setBy] = useState(len(Math.abs(first)));
  const [before, setBefore] = useState(String(round2((format?.spaceBefore ?? 0) / 20)));
  const [after, setAfter] = useState(String(round2((format?.spaceAfter ?? 0) / 20)));
  const [spacing, setSpacing] = useState<Spacing>(initialSpacing.kind);
  const [at, setAt] = useState(initialSpacing.at);
  const [flags, setFlags] = useState<Partial<Record<Flag, boolean>>>({});
  /** What the paragraph has now (checkbox states and outline level shown, not sent). */
  const [current, setCurrent] = useState<ParagraphCurrent | null>(null);
  useEffect(() => {
    if (!query) return;
    let live = true;
    void Promise.all([query({ cmd: 'revealFormatting' }), query({ cmd: 'pageLayout' })]).then(
      ([r, l]) => {
        if (live) setCurrent(paragraphCurrent(r?.styleMgr?.reveal ?? [], l?.pageLayout));
      },
    );
    return () => {
      live = false;
    };
  }, [query]);
  const [touched, setTouched] = useState<Set<string>>(new Set());
  const touch = (k: string) => setTouched((s) => new Set(s).add(k));

  const submit = async () => {
    const f: Record<string, string | number | boolean> = {};
    if (touched.has('align')) f.align = align;
    if (touched.has('outline') && outline) f.outlineLevel = Number(outline);
    if (touched.has('left')) f.indentLeft = Math.round(Math.max(0, num(left)) * per);
    if (touched.has('right')) f.indentRight = Math.round(Math.max(0, num(right)) * per);
    if (touched.has('special')) {
      const tw = Math.round(Math.max(0, num(by)) * per);
      f.firstLine = special === 'none' ? 0 : special === 'hanging' ? -tw : tw;
    }
    if (touched.has('before')) f.spaceBefore = Math.round(Math.max(0, num(before)) * 20);
    if (touched.has('after')) f.spaceAfter = Math.round(Math.max(0, num(after)) * 20);
    if (touched.has('spacing')) {
      const v = num(at);
      f.lineSpacing =
        spacing === 'atLeast' || spacing === 'exactly'
          ? `${spacing}:${Math.round(Math.max(1, v) * 20)}`
          : spacing === 'multiple'
            ? `multiple:${Math.round(Math.max(0.06, v) * 240)}`
            : spacing;
    }
    for (const [k, v] of Object.entries(flags)) f[k] = v;
    if (Object.keys(f).length > 0) {
      await run({ cmd: 'formatParagraph', format: { kind: 'props', format: f } });
    }
    onClose();
  };

  const lengthField = (
    id: string,
    label: string,
    value: string,
    set: (v: string) => void,
    suffix: string,
    disabled = false,
  ) => (
    <label className={styles.field}>
      <span>{label}</span>
      <input
        type="number"
        step={0.1}
        min={0}
        data-testid={`para-${id}`}
        disabled={disabled}
        value={value}
        onChange={(e) => {
          set(e.target.value);
          touch(id === 'by' ? 'special' : id === 'at' ? 'spacing' : id);
        }}
      />
      <span className={styles.unit}>{suffix.trim()}</span>
    </label>
  );

  const check = (k: Flag) => (
    <label key={k} className={styles.field}>
      <input
        type="checkbox"
        data-testid={`para-${k}`}
        checked={flags[k] ?? current?.flags[k] ?? k === 'widowControl'}
        onChange={(e) => setFlags((s) => ({ ...s, [k]: e.target.checked }))}
      />
      {t(`paragraphDialog.${k}`)}
    </label>
  );

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('paragraphDialog.title')}
      testId="paragraph-dialog"
      width={480}
      footer={
        <>
          {onTabs && (
            <button
              type="button"
              className={styles.dialogButton}
              data-testid="paragraph-tabs"
              onClick={onTabs}
            >
              {t('paragraphDialog.tabs')}
            </button>
          )}
          <button type="button" className={styles.dialogButton} onClick={onClose}>
            {t('security.cancel')}
          </button>
          <button
            type="button"
            className={styles.dialogPrimary}
            data-testid="paragraph-ok"
            onClick={() => void submit()}
          >
            {t('listDialog.ok')}
          </button>
        </>
      }
    >
      <div role="tablist" className={styles.fieldset}>
        {(['indents', 'breaks'] as const).map((k) => (
          <button
            key={k}
            type="button"
            role="tab"
            aria-selected={tab === k}
            data-testid={`para-tab-${k}`}
            className={styles.dialogButton}
            onClick={() => setTab(k)}
          >
            {t(`paragraphDialog.${k}`)}
          </button>
        ))}
      </div>
      {tab === 'indents' ? (
        <div role="tabpanel" className={styles.formGrid}>
          <label className={styles.field}>
            <span>{t('paragraphDialog.alignment')}</span>
            <select
              data-testid="para-align"
              value={align}
              onChange={(e) => {
                setAlign(e.target.value);
                touch('align');
              }}
            >
              {(['left', 'center', 'right', 'both'] as const).map((a) => (
                <option key={a} value={a}>
                  {t(`paragraphDialog.align.${a}`)}
                </option>
              ))}
            </select>
          </label>
          <label className={styles.field}>
            <span>{t('paragraphDialog.outline')}</span>
            <select
              data-testid="para-outline"
              value={outline || current?.outline || ''}
              onChange={(e) => {
                setOutline(e.target.value);
                touch('outline');
              }}
            >
              <option value="">{t('paragraphDialog.unchanged')}</option>
              <option value="10">{t('paragraphDialog.bodyText')}</option>
              {[1, 2, 3, 4, 5, 6, 7, 8, 9].map((l) => (
                <option key={l} value={String(l)}>
                  {t('paragraphDialog.level', { level: l })}
                </option>
              ))}
            </select>
          </label>
          {/* Mirror indents: inside / outside on facing pages (§17.3.1.18). */}
          {lengthField(
            'left',
            flags.mirrorIndents ? t('paragraphDialog.inside') : t('docR4.left'),
            left,
            setLeft,
            unit,
          )}
          {lengthField(
            'right',
            flags.mirrorIndents ? t('paragraphDialog.outside') : t('docR4.right'),
            right,
            setRight,
            unit,
          )}
          {check('mirrorIndents')}
          <label className={styles.field}>
            <span>{t('paragraphDialog.special')}</span>
            <select
              data-testid="para-special"
              value={special}
              onChange={(e) => {
                setSpecial(e.target.value as Special);
                touch('special');
              }}
            >
              {(['none', 'firstLine', 'hanging'] as const).map((s) => (
                <option key={s} value={s}>
                  {t(`paragraphDialog.specials.${s}`)}
                </option>
              ))}
            </select>
          </label>
          {lengthField('by', t('paragraphDialog.by'), by, setBy, unit, special === 'none')}
          {lengthField('before', t('docR4.before'), before, setBefore, 'pt')}
          {lengthField('after', t('docR4.after'), after, setAfter, 'pt')}
          <label className={styles.field}>
            <span>{t('paragraphDialog.lineSpacing')}</span>
            <select
              data-testid="para-spacing"
              value={spacing}
              onChange={(e) => {
                const v = e.target.value as Spacing;
                setSpacing(v);
                if (v === 'single') setAt('1');
                if (v === '1.5') setAt('1.5');
                if (v === 'double') setAt('2');
                if (v === 'atLeast' || v === 'exactly') setAt('12');
                touch('spacing');
              }}
            >
              {(['single', '1.5', 'double', 'atLeast', 'exactly', 'multiple'] as const).map(
                (s) => (
                  <option key={s} value={s}>
                    {t(`paragraphDialog.spacings.${s === '1.5' ? 'oneHalf' : s}`)}
                  </option>
                ),
              )}
            </select>
          </label>
          {lengthField(
            'at',
            t('paragraphDialog.at'),
            at,
            setAt,
            spacing === 'atLeast' || spacing === 'exactly' ? 'pt' : '×',
            spacing === 'single' || spacing === '1.5' || spacing === 'double',
          )}
          {check('contextualSpacing')}
        </div>
      ) : (
        <div role="tabpanel" className={styles.formGrid}>
          {FLAGS.map(check)}
        </div>
      )}
    </Dialog>
  );
}
