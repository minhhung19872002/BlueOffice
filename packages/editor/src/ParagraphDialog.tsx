import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, EditResult, FormatState, RevealItem } from '@blueoffice/platform';
import {
  accelText,
  Dialog,
  DialogButton,
  DialogButtons,
  DialogCheck,
  DialogField,
  DialogGroup,
  DialogTabs,
  lengthUnit,
  POINTS,
  Spin,
  type SpinUnit,
} from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import own from './dialogControls.module.css';

type Run = (cmd: EditCommand) => Promise<EditResult | null>;

type Special = 'none' | 'firstLine' | 'hanging';
type Spacing = 'single' | '1.5' | 'double' | 'atLeast' | 'exactly' | 'multiple';
type Flag =
  | 'widowControl'
  | 'keepNext'
  | 'keepLines'
  | 'pageBreakBefore'
  | 'suppressLineNumbers'
  | 'suppressAutoHyphens'
  | 'contextualSpacing'
  | 'mirrorIndents'
  | 'collapsed';

/** `Multiple` counts in lines (240ths). */
const LINES: SpinUnit = { suffix: '', per: 240, step: 0.5 };
const FIXED: Partial<Record<Spacing, number>> = { single: 240, '1.5': 360, double: 480 };

/** The line spacing choice of the paragraph state (§17.3.1.33 spacing line / lineRule). */
function spacingOf(f: FormatState | null): { kind: Spacing; at: number } {
  const ls = f?.lineSpacing;
  if (!ls) return { kind: 'single', at: 240 };
  if (ls.rule === 'atLeast') return { kind: 'atLeast', at: ls.value };
  if (ls.rule === 'exact') return { kind: 'exactly', at: ls.value };
  const fixed = (Object.keys(FIXED) as Spacing[]).find((k) => FIXED[k] === ls.value);
  return { kind: fixed ?? 'multiple', at: ls.value };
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
  if (layout?.suppressLineNumbers !== undefined)
    flags.suppressLineNumbers = layout.suppressLineNumbers;
  if (layout?.suppressAutoHyphens !== undefined)
    flags.suppressAutoHyphens = layout.suppressAutoHyphens;
  const level = Number(para.get('outlineLevel'));
  return {
    outline: Number.isInteger(level) && level >= 1 && level <= 9 ? String(level) : '10',
    flags,
  };
}

/** Grey lines standing for the paragraph and its neighbours, with the values of the dialog. */
function ParagraphPreview({
  v,
}: {
  v: {
    align: string;
    left: number;
    right: number;
    first: number;
    before: number;
    after: number;
    line: number;
  };
}) {
  const W = 260;
  const width = 216;
  const x0 = (W - width) / 2;
  // 6.5 inches of text across the picture.
  const k = width / 9360;
  const fit = (tw: number) => Math.max(-20, Math.min(120, tw * k));
  const left = fit(v.left);
  const right = fit(v.right);
  const gap = Math.max(4, Math.min(16, v.line * 6));
  const lines: { x: number; w: number; y: number; own: boolean }[] = [];
  let y = 8;
  for (let i = 0; i < 3; i += 1, y += 5) lines.push({ x: x0, w: width, y, own: false });
  y += Math.min(24, v.before / 30);
  for (let i = 0; i < 5; i += 1, y += gap) {
    const from = left + (i === 0 ? fit(v.first) : 0);
    const room = Math.max(10, width - from - right);
    const w = i === 4 ? room * 0.55 : v.align === 'both' ? room : room * [1, 0.94, 0.98, 0.92][i]!;
    const at = v.align === 'right' ? room - w : v.align === 'center' ? (room - w) / 2 : 0;
    lines.push({ x: x0 + from + at, w, y, own: true });
  }
  y += Math.min(24, v.after / 30);
  for (let i = 0; i < 3; i += 1, y += 5) lines.push({ x: x0, w: width, y, own: false });
  return (
    <div className={own.preview} data-testid="para-preview" aria-hidden="true">
      <svg width={W} height={Math.max(120, y + 4)}>
        {lines.map((l) => (
          <rect
            key={l.y}
            x={l.x}
            y={l.y}
            width={l.w}
            height="2.5"
            fill={l.own ? '#222' : '#b8b8b8'}
          />
        ))}
      </svg>
    </div>
  );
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
  const unit = lengthUnit(language);
  const first = format?.firstLine ?? 0;
  const [tab, setTab] = useState<'indents' | 'breaks'>('indents');
  const [align, setAlign] = useState<string>(
    { Center: 'center', Right: 'right', Justify: 'both' }[format?.align as string] ?? 'left',
  );
  const [outline, setOutline] = useState('');
  const [left, setLeft] = useState(format?.indentLeft ?? 0);
  const [right, setRight] = useState(format?.indentRight ?? 0);
  const [special, setSpecial] = useState<Special>(
    first > 0 ? 'firstLine' : first < 0 ? 'hanging' : 'none',
  );
  const [by, setBy] = useState<number | null>(first === 0 ? null : Math.abs(first));
  const [before, setBefore] = useState(format?.spaceBefore ?? 0);
  const [after, setAfter] = useState(format?.spaceAfter ?? 0);
  const [spacing, setSpacing] = useState<Spacing>(() => spacingOf(format).kind);
  const [at, setAt] = useState(() => spacingOf(format).at);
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
  const level = outline || current?.outline || '10';

  /** The values as `props` fields: all of them, or those the person changed. */
  const values = (all: boolean): Record<string, string | number | boolean> => {
    const f: Record<string, string | number | boolean> = {};
    const has = (k: string) => all || touched.has(k);
    if (has('align')) f.align = align;
    if (touched.has('outline') && outline) f.outlineLevel = Number(outline);
    if (has('left')) f.indentLeft = left;
    if (has('right')) f.indentRight = right;
    if (has('special')) f.firstLine = firstLine;
    if (has('before')) f.spaceBefore = before;
    if (has('after')) f.spaceAfter = after;
    if (has('spacing')) f.lineSpacing = FIXED[spacing] ? spacing : `${spacing}:${at}`;
    return { ...f, ...flags };
  };
  const firstLine = special === 'none' ? 0 : special === 'hanging' ? -(by ?? 0) : (by ?? 0);

  const submit = async () => {
    const f = values(false);
    if (Object.keys(f).length > 0) {
      await run({ cmd: 'formatParagraph', format: { kind: 'props', format: f } });
    }
    onClose();
  };
  const setDefault = async () => {
    await run({ cmd: 'setDocDefaults', format: values(true) });
    onClose();
  };

  const spin = (
    id: string,
    label: string,
    value: number | null,
    set: (v: number) => void,
    u: SpinUnit,
    opt: { width?: number; min?: number; max?: number; key?: string } = {},
  ) => (
    <DialogField text={t(label)} width={opt.width}>
      <Spin
        testId={`para-${id}`}
        unit={u}
        min={opt.min}
        max={opt.max}
        value={value}
        onChange={(v) => {
          set(v);
          touch(opt.key ?? id);
        }}
      />
    </DialogField>
  );
  const check = (k: Flag, disabled = false) => (
    <DialogCheck
      key={k}
      text={t(`dlg.para.${k}`)}
      testId={`para-${k}`}
      disabled={disabled}
      checked={flags[k] ?? current?.flags[k] ?? k === 'widowControl'}
      onChange={(on) => setFlags((s) => ({ ...s, [k]: on }))}
    />
  );
  const mirrored = !!flags.mirrorIndents;

  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('dlg.para.title')}
      testId="paragraph-dialog"
      width={460}
      footer={
        <DialogButtons
          testId="paragraph-ok"
          onOk={() => void submit()}
          onCancel={onClose}
          ok={t('dlg.ok')}
          cancel={t('dlg.cancel')}
        >
          {onTabs && (
            <DialogButton text={t('dlg.para.tabs')} testId="paragraph-tabs" onClick={onTabs} />
          )}
          <DialogButton
            text={t('dlg.setDefault')}
            testId="paragraph-set-default"
            onClick={() => void setDefault()}
          />
        </DialogButtons>
      }
    >
      <DialogTabs
        label={t('dlg.para.title')}
        testId="para-tab"
        value={tab}
        onChange={setTab}
        tabs={[
          { id: 'indents', label: t('dlg.para.indents') },
          { id: 'breaks', label: t('dlg.para.breaks') },
        ]}
      />
      {tab === 'indents' ? (
        <div role="tabpanel" className={own.page}>
          <DialogGroup title={t('dlg.para.general')}>
            <DialogField text={t('dlg.para.alignment')} width={84}>
              <select
                data-testid="para-align"
                data-autofocus
                style={{ flex: 'none', width: 128 }}
                value={align}
                onChange={(e) => {
                  setAlign(e.target.value);
                  touch('align');
                }}
              >
                {(['left', 'center', 'right', 'both'] as const).map((a) => (
                  <option key={a} value={a}>
                    {t(`dlg.para.align.${a}`)}
                  </option>
                ))}
              </select>
            </DialogField>
            <div className={own.columns}>
              <DialogField text={t('dlg.para.outline')} width={84}>
                <select
                  data-testid="para-outline"
                  style={{ flex: 'none', width: 128 }}
                  value={level}
                  onChange={(e) => {
                    setOutline(e.target.value);
                    touch('outline');
                  }}
                >
                  <option value="10">{t('dlg.para.bodyText')}</option>
                  {[1, 2, 3, 4, 5, 6, 7, 8, 9].map((l) => (
                    <option key={l} value={String(l)}>
                      {t('dlg.para.level', { level: l })}
                    </option>
                  ))}
                </select>
              </DialogField>
              {check('collapsed', level === '10')}
            </div>
          </DialogGroup>
          <DialogGroup title={t('dlg.para.indentation')}>
            <div className={own.columns} style={{ justifyContent: 'space-between' }}>
              <div className={own.stack}>
                {/* Mirror indents: inside / outside on facing pages (§17.3.1.18). */}
                {spin('left', mirrored ? 'dlg.para.inside' : 'dlg.para.left', left, setLeft, unit, {
                  width: 56,
                  min: -31680,
                })}
                {spin(
                  'right',
                  mirrored ? 'dlg.para.outside' : 'dlg.para.right',
                  right,
                  setRight,
                  unit,
                  { width: 56, min: -31680 },
                )}
              </div>
              <DialogField text={t('dlg.para.special')} above>
                <select
                  data-testid="para-special"
                  style={{ width: 104 }}
                  value={special}
                  onChange={(e) => {
                    const s = e.target.value as Special;
                    setSpecial(s);
                    // Half an inch (1.27 cm) to start with, as the reference.
                    setBy(s === 'none' ? null : (by ?? 720));
                    touch('special');
                  }}
                >
                  {(['none', 'firstLine', 'hanging'] as const).map((s) => (
                    <option key={s} value={s}>
                      {t(`dlg.para.specials.${s}`)}
                    </option>
                  ))}
                </select>
              </DialogField>
              <DialogField text={t('dlg.para.by')} above>
                <Spin
                  testId="para-by"
                  unit={unit}
                  value={by}
                  onChange={(v) => {
                    setBy(v);
                    if (special === 'none') setSpecial('firstLine');
                    touch('special');
                  }}
                />
              </DialogField>
            </div>
            {check('mirrorIndents')}
          </DialogGroup>
          <DialogGroup title={t('dlg.para.spacing')}>
            <div className={own.columns} style={{ justifyContent: 'space-between' }}>
              <div className={own.stack}>
                {spin('before', 'dlg.para.before', before, setBefore, POINTS, { width: 56 })}
                {spin('after', 'dlg.para.after', after, setAfter, POINTS, { width: 56 })}
              </div>
              <DialogField text={t('dlg.para.lineSpacing')} above>
                <select
                  data-testid="para-spacing"
                  style={{ width: 104 }}
                  value={spacing}
                  onChange={(e) => {
                    const v = e.target.value as Spacing;
                    setSpacing(v);
                    setAt(FIXED[v] ?? (v === 'multiple' ? 720 : 240));
                    touch('spacing');
                  }}
                >
                  {(['single', '1.5', 'double', 'atLeast', 'exactly', 'multiple'] as const).map(
                    (s) => (
                      <option key={s} value={s}>
                        {t(`dlg.para.spacings.${s === '1.5' ? 'oneHalf' : s}`)}
                      </option>
                    ),
                  )}
                </select>
              </DialogField>
              <DialogField text={t('dlg.para.at')} above>
                <Spin
                  testId="para-at"
                  unit={
                    spacing === 'atLeast' || spacing === 'exactly' ? { ...POINTS, step: 1 } : LINES
                  }
                  min={spacing === 'atLeast' || spacing === 'exactly' ? 20 : 15}
                  emptyAt={720}
                  // Single, 1.5 and double say it themselves; a number typed makes it Multiple.
                  value={FIXED[spacing] ? null : at}
                  onChange={(v) => {
                    if (FIXED[spacing]) setSpacing('multiple');
                    setAt(v);
                    touch('spacing');
                  }}
                />
              </DialogField>
            </div>
            {check('contextualSpacing')}
          </DialogGroup>
          <DialogGroup title={t('dlg.preview')}>
            <ParagraphPreview
              v={{
                align,
                left,
                right,
                first: firstLine,
                before,
                after,
                line: FIXED[spacing] || spacing === 'multiple' ? at / 240 : at / 260,
              }}
            />
          </DialogGroup>
        </div>
      ) : (
        <div role="tabpanel" className={own.page} aria-label={accelText(t('dlg.para.breaks'))}>
          <DialogGroup title={t('dlg.para.pagination')}>
            {(['widowControl', 'keepNext', 'keepLines', 'pageBreakBefore'] as const).map((k) =>
              check(k),
            )}
          </DialogGroup>
          <DialogGroup title={t('dlg.para.exceptions')}>
            {(['suppressLineNumbers', 'suppressAutoHyphens'] as const).map((k) => check(k))}
          </DialogGroup>
          <DialogGroup title={t('dlg.preview')}>
            <ParagraphPreview
              v={{ align, left, right, first: firstLine, before, after, line: at / 240 }}
            />
          </DialogGroup>
        </div>
      )}
    </Dialog>
  );
}
