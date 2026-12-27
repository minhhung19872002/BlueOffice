/**
 * BlueSlide master view and Design tab (SLIDE-MASTER-001): the contextual
 * "Slide master" ribbon tab, the Design tab (themes, variants, slide size,
 * background, layouts), the slide size and rename dialogs. Every action is a
 * registry command that sends one engine command (undoable there).
 */
import type { CommandRegistry } from '@blueoffice/editor';
import { useTranslation } from '@blueoffice/i18n';
import {
  SLIDE_PLACEHOLDER_KINDS,
  SLIDE_SIZE_MAX,
  SLIDE_SIZE_MIN,
  SLIDE_SIZES,
  type SlideCommand,
  type SlideDesignInfo,
  type SlideEditResult,
  type SlideMasterElements,
  type SlideMasterItem,
  type SlideSizeMode,
} from '@blueoffice/platform';
import { Dialog } from '@blueoffice/ui';
import { useState } from 'react';
import styles from './masterView.module.css';

/** 1 cm = 360 000 EMU (§20.1.10.16 ST_Coordinate: 914 400 EMU per inch). */
export const EMU_PER_CM = 360_000;

/** What the master / design commands look at. */
export interface MasterState {
  hasDeck: boolean;
  /** The master view is open. */
  masterView?: boolean;
  /** Kind of the current view slide. */
  masterItem?: 'master' | 'layout';
  /** The current layout hides the master graphics. */
  hideGraphics?: boolean;
  /** The current master is preserved. */
  preserved?: boolean;
  /** The current layout has a title / footers. */
  layoutTitle?: boolean;
  layoutFooters?: boolean;
  /** The placeholders of the current master. */
  elements?: SlideMasterElements;
}

/** State fields of the current view slide. */
export function masterState(edit: SlideEditResult | null): Omit<MasterState, 'hasDeck'> {
  const items = edit?.masterView?.items;
  if (!items) return { masterView: false };
  const item: SlideMasterItem | undefined = items[edit.slide];
  return {
    masterView: true,
    masterItem: item?.kind,
    hideGraphics: item?.hideGraphics,
    preserved: item
      ? items.find((x) => x.kind === 'master' && x.master === item.master)?.preserved
      : false,
    layoutTitle: item?.title,
    layoutFooters: item?.footers,
    elements: item?.elements,
  };
}

/** A custom slide size in centimetres → EMU, or `null` outside §19.2.1.39's range. */
export function sizeFromCm(width: number, height: number): { cx: number; cy: number } | null {
  if (!Number.isFinite(width) || !Number.isFinite(height)) return null;
  const cx = Math.round(width * EMU_PER_CM);
  const cy = Math.round(height * EMU_PER_CM);
  const ok = (v: number) => v >= SLIDE_SIZE_MIN && v <= SLIDE_SIZE_MAX;
  return ok(cx) && ok(cy) ? { cx, cy } : null;
}

/** Standard bytes → base64 (theme files sent through the JSON bridge). */
export function toBase64(bytes: Uint8Array): string {
  let bin = '';
  const step = 0x8000;
  for (let i = 0; i < bytes.length; i += step) {
    bin += String.fromCharCode(...bytes.subarray(i, i + step));
  }
  return btoa(bin);
}

export interface MasterDeps {
  run: (cmd: SlideCommand) => void;
  /** Opens the slide size dialog. */
  openSize: () => void;
  /** Opens the box with the placeholders of the current master. */
  openElements: () => void;
  /** Opens the rename dialog for the current master / layout. */
  openRename: () => void;
  /** Lets the user pick a `.thmx` / `.pptx` and returns its bytes. */
  pickThemeFile: () => Promise<Uint8Array | null>;
  /** Localised default names. */
  names: () => { layout: string; master: string };
}

/** Registers the master view and Design commands (`master.*`, `design.*`, `view.slideMaster`). */
export function registerMasterCommands<S extends MasterState>(
  reg: CommandRegistry<S>,
  deps: MasterDeps,
): void {
  const deck = (s: S) => s.hasDeck;
  const inView = (s: S) => s.hasDeck && !!s.masterView;
  const onLayout = (s: S) => inView(s) && s.masterItem === 'layout';
  const normal = (s: S) => s.hasDeck && !s.masterView;
  const simple = (id: string, cmd: SlideCommand, isEnabled: (s: S) => boolean) =>
    reg.register({ id, isEnabled, run: () => deps.run(cmd) });

  reg.register({
    id: 'view.slideMaster',
    isEnabled: deck,
    isChecked: (s) => !!s.masterView,
    run: () => deps.run({ cmd: 'masterView', on: true }),
  });
  simple('master.close', { cmd: 'masterView', on: false }, inView);
  reg.register({
    id: 'master.insertLayout',
    isEnabled: inView,
    run: () => deps.run({ cmd: 'insertLayout', name: deps.names().layout }),
  });
  reg.register({
    id: 'master.insertMaster',
    isEnabled: inView,
    run: () => deps.run({ cmd: 'addMaster', name: deps.names().master }),
  });
  simple('master.duplicateLayout', { cmd: 'duplicateLayout' }, onLayout);
  simple('master.delete', { cmd: 'deleteMasterItem' }, inView);
  reg.register({ id: 'master.rename', isEnabled: inView, run: deps.openRename });
  reg.register({
    id: 'master.preserve',
    isEnabled: inView,
    isChecked: (s) => !!s.preserved,
    run: () => undefined,
  });
  // The registry has no access to the state inside `run`: toggles get one id per value.
  simple('master.preserve.on', { cmd: 'preserveMaster', on: true }, inView);
  simple('master.preserve.off', { cmd: 'preserveMaster', on: false }, inView);
  for (const kind of SLIDE_PLACEHOLDER_KINDS) {
    simple(`master.placeholder.${kind}`, { cmd: 'insertPlaceholder', kind }, onLayout);
  }
  simple('master.title.on', { cmd: 'layoutElements', title: true }, onLayout);
  simple('master.title.off', { cmd: 'layoutElements', title: false }, onLayout);
  simple('master.footers.on', { cmd: 'layoutElements', footers: true }, onLayout);
  simple('master.footers.off', { cmd: 'layoutElements', footers: false }, onLayout);
  simple(
    'design.hideGraphics.on',
    { cmd: 'hideBackgroundGraphics', hide: true },
    (s) => normal(s) || onLayout(s),
  );
  simple(
    'design.hideGraphics.off',
    { cmd: 'hideBackgroundGraphics', hide: false },
    (s) => normal(s) || onLayout(s),
  );
  simple('design.resetBackground', { cmd: 'setBackground' }, deck);
  reg.register({
    id: 'master.elements',
    isEnabled: (s) => inView(s) && s.masterItem === 'master',
    run: deps.openElements,
  });
  reg.register({ id: 'design.slideSize', isEnabled: deck, run: deps.openSize });
  reg.register({
    id: 'design.themeFile',
    isEnabled: deck,
    run: async () => {
      const bytes = await deps.pickThemeFile();
      if (bytes) deps.run({ cmd: 'applyTheme', file: toBase64(bytes) });
    },
  });
}

/** Commands for one design (built-in theme, colour / font variant). */
export function registerDesignChoices<S extends MasterState>(
  reg: CommandRegistry<S>,
  run: (cmd: SlideCommand) => void,
  design: SlideDesignInfo | undefined,
): () => void {
  const off: (() => void)[] = [];
  const deck = (s: S) => s.hasDeck;
  for (const c of design?.themes ?? []) {
    off.push(
      reg.register({
        id: `design.theme.${c.id}`,
        isEnabled: deck,
        run: () => run({ cmd: 'applyTheme', builtin: c.id }),
      }),
    );
  }
  for (const c of design?.colorVariants ?? []) {
    off.push(
      reg.register({
        id: `design.colors.${c.id}`,
        isEnabled: deck,
        run: () => run({ cmd: 'themeVariant', colors: c.id }),
      }),
    );
  }
  for (const c of design?.grounds ?? []) {
    off.push(
      reg.register({
        id: `design.ground.${c.id}`,
        isEnabled: deck,
        isChecked: () => design?.ground === c.id,
        run: () => run({ cmd: 'themeVariant', ground: c.id }),
      }),
    );
  }
  for (const c of design?.fontVariants ?? []) {
    off.push(
      reg.register({
        id: `design.fonts.${c.id}`,
        isEnabled: deck,
        run: () => run({ cmd: 'themeVariant', fonts: c.id }),
      }),
    );
  }
  return () => off.forEach((f) => f());
}

export interface SlideSizeDialogProps {
  open: boolean;
  /** Current size, EMU. */
  cx: number;
  cy: number;
  onClose: () => void;
  onApply: (cmd: Extract<SlideCommand, { cmd: 'setSlideSize' }>) => void;
}

type Preset = 'standard' | 'widescreen' | 'custom';

/** Slide size: 4:3, 16:9 or custom (cm), with "scale" or "fit" of the content. */
export function SlideSizeDialog(props: SlideSizeDialogProps) {
  // Mounted while open: the fields start from the current size each time.
  return props.open ? <SlideSizeForm {...props} /> : null;
}

function SlideSizeForm({ open, cx, cy, onClose, onApply }: SlideSizeDialogProps) {
  const { t } = useTranslation();
  const initial: Preset =
    cx === SLIDE_SIZES.standard.cx && cy === SLIDE_SIZES.standard.cy
      ? 'standard'
      : cx === SLIDE_SIZES.widescreen.cx && cy === SLIDE_SIZES.widescreen.cy
        ? 'widescreen'
        : 'custom';
  const [preset, setPreset] = useState<Preset>(initial);
  const [w, setW] = useState(String(Math.round((cx / EMU_PER_CM) * 100) / 100));
  const [h, setH] = useState(String(Math.round((cy / EMU_PER_CM) * 100) / 100));
  const [mode, setMode] = useState<SlideSizeMode>('fit');
  const custom = sizeFromCm(Number(w), Number(h));
  const size =
    preset === 'custom'
      ? custom && { ...custom, kind: 'custom' }
      : { cx: SLIDE_SIZES[preset].cx, cy: SLIDE_SIZES[preset].cy, kind: SLIDE_SIZES[preset].kind };
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title={t('slideEditor.design.slideSize')}
      testId="slide-size-dialog"
      footer={
        <>
          <button type="button" onClick={onClose}>
            {t('slideEditor.cancel')}
          </button>
          <button
            type="button"
            data-testid="slide-size-ok"
            disabled={!size}
            onClick={() => {
              if (!size) return;
              onApply({
                cmd: 'setSlideSize',
                cx: size.cx,
                cy: size.cy,
                ...(size.kind ? { kind: size.kind } : {}),
                mode,
              });
            }}
          >
            {t('slideEditor.design.apply')}
          </button>
        </>
      }
    >
      <fieldset className={styles.form}>
        <legend>{t('slideEditor.design.size')}</legend>
        {(['standard', 'widescreen', 'custom'] as const).map((p) => (
          <label key={p} className={styles.row}>
            <input
              type="radio"
              name="slide-size"
              data-testid={`slide-size-${p}`}
              checked={preset === p}
              onChange={() => setPreset(p)}
            />
            {t(`slideEditor.design.size_${p}`)}
          </label>
        ))}
        {preset === 'custom' && (
          <div className={styles.row}>
            <label>
              {t('slideEditor.design.widthCm')}
              <input
                type="number"
                step="0.01"
                data-testid="slide-size-width"
                value={w}
                onChange={(e) => setW(e.target.value)}
              />
            </label>
            <label>
              {t('slideEditor.design.heightCm')}
              <input
                type="number"
                step="0.01"
                data-testid="slide-size-height"
                value={h}
                onChange={(e) => setH(e.target.value)}
              />
            </label>
          </div>
        )}
        {preset === 'custom' && !custom && (
          <p role="alert" className={styles.hint}>
            {t('slideEditor.design.sizeRange')}
          </p>
        )}
      </fieldset>
      <fieldset className={styles.form}>
        <legend>{t('slideEditor.design.content')}</legend>
        {(['scale', 'fit'] as const).map((m) => (
          <label key={m} className={styles.row}>
            <input
              type="radio"
              name="slide-size-mode"
              data-testid={`slide-size-${m}`}
              checked={mode === m}
              onChange={() => setMode(m)}
            />
            {t(`slideEditor.design.mode_${m}`)}
          </label>
        ))}
      </fieldset>
    </Dialog>
  );
}

export interface RenameDialogProps {
  open: boolean;
  initial: string;
  onClose: () => void;
  onRename: (name: string) => void;
}

/** Rename the current master or layout. */
export function RenameDialog(props: RenameDialogProps) {
  return props.open ? <RenameForm {...props} /> : null;
}

function RenameForm({ open, initial, onClose, onRename }: RenameDialogProps) {
  const { t } = useTranslation();
  const [name, setName] = useState(initial);
  const ok = name.trim().length > 0;
  return (
    <Dialog
      open={open}
      onOpenChange={(o) => !o && onClose()}
      title={t('slideEditor.master.rename')}
      testId="master-rename-dialog"
      footer={
        <>
          <button type="button" onClick={onClose}>
            {t('slideEditor.cancel')}
          </button>
          <button
            type="button"
            data-testid="master-rename-ok"
            disabled={!ok}
            onClick={() => ok && onRename(name.trim())}
          >
            {t('slideEditor.master.rename')}
          </button>
        </>
      }
    >
      <label className={styles.form}>
        {t('slideEditor.master.name')}
        <input
          data-testid="master-rename-input"
          value={name}
          onChange={(e) => setName(e.target.value)}
          autoFocus
        />
      </label>
    </Dialog>
  );
}

/** Label of a master view thumbnail (name and number of slides using it). */
export function masterThumbLabel(
  t: (key: string, o?: Record<string, unknown>) => string,
  item: SlideMasterItem,
): string {
  return t(
    item.kind === 'master' ? 'slideEditor.master.thumbMaster' : 'slideEditor.master.thumbLayout',
    {
      name: item.name || t('slideEditor.master.unnamed'),
      count: item.uses,
    },
  );
}
