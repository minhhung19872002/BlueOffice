/**
 * Customize Colors and Customize Fonts (ECMA-376 Part 1, §20.1.6.2 clrScheme, §20.1.4.1.18
 * fontScheme): the twelve colours or the two typefaces of the theme, a sample and a name. Saving
 * keeps the set on this device and puts it on the current theme in one undoable step.
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  SlideCommand,
  SlideDesignInfo,
  SlideNamedColors,
  SlidePaintPalette,
} from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useEffect, useId, useState, type ReactNode } from 'react';
import {
  allColors,
  customDesign,
  freeName,
  keepColors,
  keepFonts,
  type NamedFonts,
} from './customDesign';
import { ColorField, plain } from './format/fields';
import type { PaletteLoader } from './format/ShapeColorMenu';
import styles from './themeDialogs.module.css';

/** The slots of a colour scheme in schema order. */
export const COLOR_SLOTS = [
  ...['dk1', 'lt1', 'dk2', 'lt2'],
  ...['accent1', 'accent2', 'accent3', 'accent4', 'accent5', 'accent6'],
  ...['hlink', 'folHlink'],
] as const;

/** What a dialog opens with: a new set, or one that is edited. */
export type ThemeSetEdit =
  { kind: 'colors'; from?: SlideNamedColors } | { kind: 'fonts'; from?: NamedFonts };

function SetDialog({
  title,
  testId,
  name,
  setName,
  valid,
  onReset,
  onClose,
  onSave,
  children,
}: {
  title: string;
  testId: string;
  name: string;
  setName: (v: string) => void;
  valid: boolean;
  onReset?: () => void;
  onClose: () => void;
  onSave: (name: string) => void;
  children: ReactNode;
}) {
  const { t } = useTranslation();
  const ok = valid && !!name.trim();
  const save = () => ok && onSave(name.trim());
  return (
    <Dialog
      open
      onOpenChange={(o) => !o && onClose()}
      title={title}
      testId={testId}
      width={520}
      footer={
        <>
          {onReset && (
            <>
              <button type="button" data-testid="theme-set-reset" onClick={onReset}>
                {t('themeSets.reset')}
              </button>
              <span className={styles.spacer} />
            </>
          )}
          <button type="button" data-testid="theme-set-save" disabled={!ok} onClick={save}>
            {t('themeSets.save')}
          </button>
          <button type="button" onClick={onClose}>
            {t('slideEditor.cancel')}
          </button>
        </>
      }
    >
      {children}
      <label className={styles.name}>
        {t('themeSets.name')}
        <input
          data-testid="theme-set-name"
          value={name}
          maxLength={255}
          onChange={(e) => setName(e.target.value)}
          onKeyDown={(e) => {
            if (e.key !== 'Enter') return;
            e.preventDefault();
            save();
          }}
        />
      </label>
    </Dialog>
  );
}

function ColorsDialog({
  design,
  from,
  load,
  run,
  onClose,
}: {
  design: SlideDesignInfo;
  from?: SlideNamedColors;
  load: PaletteLoader;
  run: (cmd: SlideCommand) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const start = from?.colors ?? design.scheme ?? [];
  const [colors, setColors] = useState(() => COLOR_SLOTS.map((_, i) => start[i] ?? '000000'));
  const [name, setName] = useState(
    () =>
      from?.name ??
      freeName(allColors(design.customColors, customDesign().colors), (n) =>
        t('themeSets.custom', { n }),
      ),
  );
  const [palette, setPalette] = useState<SlidePaintPalette | null>(null);
  useEffect(() => {
    let here = true;
    void load().then((p) => here && setPalette(p));
    return () => {
      here = false;
    };
  }, [load]);
  const ground = (back: number, text: number) => (
    <span
      className={styles.ground}
      style={{ background: `#${colors[back]}`, color: `#${colors[text]}` }}
    >
      <b>{t('themeSets.text')}</b>
      <span className={styles.bars}>
        {colors.slice(4, 10).map((c, i) => (
          <span key={i} style={{ background: `#${c}`, height: `${40 + ((i * 23) % 60)}%` }} />
        ))}
      </span>
      <span className={styles.links}>
        <span style={{ color: `#${colors[10]}` }}>{t('themeSets.slot.hlink')}</span>
        <span style={{ color: `#${colors[11]}` }}>{t('themeSets.slot.folHlink')}</span>
      </span>
    </span>
  );
  return (
    <SetDialog
      title={t('themeSets.colorsTitle')}
      testId="theme-colors-dialog"
      name={name}
      setName={setName}
      valid
      onReset={() => setColors(COLOR_SLOTS.map((_, i) => start[i] ?? '000000'))}
      onClose={onClose}
      onSave={(n) => {
        keepColors({ name: n, colors }, from?.name);
        run({ cmd: 'setThemeParts', colors, name: n });
        onClose();
      }}
    >
      <div className={styles.columns}>
        <fieldset className={styles.slots}>
          <legend>{t('themeSets.themeColors')}</legend>
          {COLOR_SLOTS.map((slot, i) => (
            <ColorField
              key={slot}
              id={`theme-color-${slot}`}
              label={t(`themeSets.slot.${slot}`)}
              value={plain(colors[i]!)}
              palette={palette}
              onChange={(c) => setColors(colors.map((x, k) => (k === i ? c.rgb : x)))}
            />
          ))}
        </fieldset>
        <div>
          <div className={styles.sample} role="img" aria-label={t('themeSets.sample')}>
            {ground(1, 2)}
            {ground(2, 1)}
          </div>
        </div>
      </div>
    </SetDialog>
  );
}

function FontsDialog({
  design,
  from,
  fonts,
  run,
  onClose,
}: {
  design: SlideDesignInfo;
  from?: NamedFonts;
  fonts: readonly string[];
  run: (cmd: SlideCommand) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation();
  const list = useId();
  const [pair, setPair] = useState<[string, string]>(from?.fonts ?? design.fontPair ?? ['', '']);
  const [name, setName] = useState(
    () => from?.name ?? freeName(customDesign().fonts, (n) => t('themeSets.custom', { n })),
  );
  const field = (i: 0 | 1, id: string, label: string) => (
    <label className={styles.field}>
      {label}
      <input
        data-testid={id}
        list={list}
        value={pair[i]}
        maxLength={255}
        onChange={(e) => setPair(i ? [pair[0], e.target.value] : [e.target.value, pair[1]])}
      />
    </label>
  );
  const chosen: [string, string] = [pair[0].trim(), pair[1].trim()];
  return (
    <SetDialog
      title={t('themeSets.fontsTitle')}
      testId="theme-fonts-dialog"
      name={name}
      setName={setName}
      valid={!!chosen[0] && !!chosen[1]}
      onClose={onClose}
      onSave={(n) => {
        keepFonts({ name: n, fonts: chosen }, from?.name);
        run({ cmd: 'setThemeParts', fonts: chosen, name: n });
        onClose();
      }}
    >
      <datalist id={list}>
        {fonts.map((f) => (
          <option key={f} value={f} />
        ))}
      </datalist>
      <div className={styles.columns}>
        <div>
          {field(0, 'theme-font-major', t('themeSets.heading'))}
          {field(1, 'theme-font-minor', t('themeSets.body'))}
        </div>
        <div className={styles.fontSample} role="img" aria-label={t('themeSets.sample')}>
          <b style={{ fontFamily: `"${pair[0]}"` }}>{t('themeSets.headingSample')}</b>
          <span style={{ fontFamily: `"${pair[1]}"` }}>{t('themeSets.bodySample')}</span>
        </div>
      </div>
    </SetDialog>
  );
}

/** The dialog that is open, if any. */
export function ThemeSetDialogs({
  edit,
  design,
  fonts,
  palette,
  run,
  onClose,
}: {
  edit: ThemeSetEdit | null;
  design: SlideDesignInfo | undefined;
  /** Typefaces offered in the list; any other name can be typed. */
  fonts: readonly string[];
  palette: PaletteLoader;
  run: (cmd: SlideCommand) => void;
  onClose: () => void;
}) {
  if (!edit || !design) return null;
  return edit.kind === 'colors' ? (
    <ColorsDialog design={design} from={edit.from} load={palette} run={run} onClose={onClose} />
  ) : (
    <FontsDialog design={design} from={edit.from} fonts={fonts} run={run} onClose={onClose} />
  );
}
