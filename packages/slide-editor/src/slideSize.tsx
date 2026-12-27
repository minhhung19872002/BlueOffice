/**
 * Design › Slide Size: Standard and Widescreen from the menu, the dialog with paper sizes, the
 * number of the first slide and the orientations, and the question what happens to content that
 * has to become smaller (§19.2.1.39 sldSz, §19.2.1.26 firstSlideNum, §19.2.1.23 notesSz).
 */
import { useTranslation } from '@blueoffice/i18n';
import {
  SLIDE_SIZE_MAX,
  SLIDE_SIZE_MIN,
  SLIDE_SIZES,
  type SlideCommand,
  type SlideSizeMode,
} from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useState } from 'react';
import { Choice, NumberField, lengthUnit, roundTo } from './format/fields';
import styles from './slideSize.module.css';

const EMU_PT = 12_700;

/** §19.7.16 ST_SlideSizeType: the long side is the width; EMU. */
const KINDS = [
  ['screen4x3', 9_144_000, 6_858_000],
  ['letter', 9_144_000, 6_858_000],
  ['ledger', 12_179_300, 9_134_475],
  ['A3', 12_801_600, 9_601_200],
  ['A4', 9_906_000, 6_858_000],
  ['B4ISO', 10_826_750, 8_120_063],
  ['B5ISO', 7_169_150, 5_376_863],
  ['B4JIS', 10_972_800, 8_229_600],
  ['B5JIS', 7_315_200, 5_486_400],
  ['hagakiCard', 4_572_000, 2_971_800],
  ['35mm', 10_287_000, 6_858_000],
  ['overhead', 9_144_000, 6_858_000],
  ['banner', 7_315_200, 914_400],
  ['screen16x9', 9_144_000, 5_143_500],
  ['screen16x10', 9_144_000, 5_715_000],
  // The size of new decks; the format has no name for it.
  ['widescreen', 12_192_000, 6_858_000],
] as const;

type Kind = (typeof KINDS)[number][0] | 'custom';
type SizeCommand = Extract<SlideCommand, { cmd: 'setSlideSize' }>;

export interface SlidePageSetup {
  cx: number;
  cy: number;
  sizeKind?: string | null;
  firstNumber?: number;
  notesLandscape?: boolean;
}

/** The entry of the list the size is shown as: its named type, else the first one as large. */
export function kindOf({ cx, cy, sizeKind }: SlidePageSetup): Kind {
  const [long, short] = [Math.max(cx, cy), Math.min(cx, cy)];
  const same = KINDS.filter(([, w, h]) => Math.abs(w - long) < 2 && Math.abs(h - short) < 2);
  return (
    (same.find(([k]) => k === sizeKind) ?? (sizeKind === 'custom' ? undefined : same[0]))?.[0] ??
    'custom'
  );
}

/** Content has to become smaller, or leave the slide, when a side gets shorter. */
export const shrinks = (from: SlidePageSetup, to: { cx: number; cy: number }) =>
  to.cx < from.cx || to.cy < from.cy;

/** The command of Standard (4:3) or Widescreen (16:9), or `null` when the deck has that size. */
export function presetSize(
  from: SlidePageSetup,
  preset: keyof typeof SLIDE_SIZES,
): SizeCommand | null {
  const { cx, cy, kind } = SLIDE_SIZES[preset];
  if (cx === from.cx && cy === from.cy) return null;
  return { cmd: 'setSlideSize', cx, cy, ...(kind ? { kind } : {}), mode: 'fit' };
}

/** What the content does on the new, smaller slide. */
export function FitDialog({
  onClose,
  onPick,
}: {
  onClose: () => void;
  onPick: (mode: SlideSizeMode) => void;
}) {
  const { t } = useTranslation();
  const choice = (mode: SlideSizeMode) => (
    <button
      type="button"
      className={styles.fit}
      data-testid={`slide-size-${mode}`}
      aria-describedby={`slide-size-${mode}-hint`}
      onClick={() => onPick(mode)}
    >
      <span className={styles.page} data-mode={mode} aria-hidden="true">
        <span />
      </span>
      <strong>{t(`slideSize.${mode}`)}</strong>
      <span id={`slide-size-${mode}-hint`}>{t(`slideSize.${mode}Hint`)}</span>
    </button>
  );
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('slideSize.fitTitle')}
      testId="slide-size-fit-dialog"
      width={480}
      footer={
        <button type="button" onClick={onClose}>
          {t('slideEditor.cancel')}
        </button>
      }
    >
      <p className={styles.ask}>{t('slideSize.ask')}</p>
      <div className={styles.fits}>
        {choice('scale')}
        {choice('fit')}
      </div>
    </Dialog>
  );
}

/** Slides sized for…, width and height, number of the first slide, orientations. */
export function SlideSizeDialog({
  setup,
  onClose,
  onApply,
}: {
  setup: SlidePageSetup;
  onClose: () => void;
  onApply: (cmd: SizeCommand) => void;
}) {
  const { t, i18n } = useTranslation();
  const unit = lengthUnit(i18n.language);
  const [kind, setKind] = useState<Kind>(() => kindOf(setup));
  const [size, setSize] = useState({ cx: setup.cx, cy: setup.cy });
  const [first, setFirst] = useState(setup.firstNumber ?? 1);
  const [notesWide, setNotesWide] = useState(!!setup.notesLandscape);
  const wide = size.cx >= size.cy;
  const turned = (cx: number, cy: number, land: boolean) =>
    cx > cy === land ? { cx, cy } : { cx: cy, cy: cx };
  const shown = (emu: number) => roundTo(emu / EMU_PT / unit.per);
  const side = (key: 'cx' | 'cy', label: string, id: string) => (
    <NumberField
      id={id}
      label={label}
      unit={unit.label}
      value={shown(size[key])}
      min={shown(SLIDE_SIZE_MIN)}
      max={shown(SLIDE_SIZE_MAX)}
      step={unit.step}
      onChange={(v) => {
        const emu = Math.round(v * unit.per * EMU_PT);
        setKind('custom');
        setSize({
          ...size,
          [key]: Math.min(SLIDE_SIZE_MAX, Math.max(SLIDE_SIZE_MIN, emu)),
        });
      }}
    />
  );
  const way = (
    name: string,
    legend: string,
    land: boolean,
    set: (land: boolean) => void,
    disabled = false,
  ) => (
    <fieldset className={styles.way} disabled={disabled}>
      <legend>{legend}</legend>
      {[false, true].map((l) => (
        <label key={String(l)}>
          <input
            type="radio"
            name={name}
            data-testid={`${name}-${l ? 'landscape' : 'portrait'}`}
            checked={land === l}
            onChange={() => set(l)}
          />
          {t(l ? 'slideSize.landscape' : 'slideSize.portrait')}
        </label>
      ))}
    </fieldset>
  );
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={t('slideEditor.design.slideSize')}
      testId="slide-size-dialog"
      width={460}
      footer={
        <>
          <button
            type="button"
            data-testid="slide-size-ok"
            onClick={() =>
              onApply({
                cmd: 'setSlideSize',
                ...size,
                ...(kind === 'widescreen' ? {} : { kind }),
                mode: 'fit',
                firstNumber: first,
                notesLandscape: notesWide,
              })
            }
          >
            {t('slideEditor.ok')}
          </button>
          <button type="button" onClick={onClose}>
            {t('slideEditor.cancel')}
          </button>
        </>
      }
    >
      <div className={styles.setup}>
        <div className={styles.column}>
          <Choice
            id="slide-size-kind"
            label={t('slideSize.sizedFor')}
            value={kind}
            options={[...KINDS.map(([k]) => k), 'custom' as const].map(
              (k) => [k, t(`slideSize.kind.${k}`)] as const,
            )}
            onChange={(k) => {
              setKind(k);
              const p = KINDS.find(([x]) => x === k);
              if (p) setSize(turned(p[1], p[2], wide));
            }}
          />
          {side('cx', t('slideSize.width'), 'slide-size-width')}
          {side('cy', t('slideSize.height'), 'slide-size-height')}
          <NumberField
            id="slide-size-first"
            label={t('slideSize.first')}
            value={first}
            min={0}
            max={9999}
            onChange={setFirst}
          />
        </div>
        <fieldset className={styles.column}>
          <legend>{t('slideSize.orientation')}</legend>
          {way(
            'slide-way',
            t('slideSize.slides'),
            wide,
            (l) => setSize(turned(size.cx, size.cy, l)),
            size.cx === size.cy,
          )}
          {way('notes-way', t('slideSize.notes'), notesWide, setNotesWide)}
        </fieldset>
      </div>
    </Dialog>
  );
}
