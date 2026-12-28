/**
 * Colours of BlueSheet with the shared picker. A colour travels as `RRGGBB` or, when it follows
 * the theme, as `RRGGBB@index,tint` (`bo_sheet::style::color_of`).
 */
import { useTranslation } from '@blueoffice/i18n';
import type { SheetCommand, SheetHost } from '@blueoffice/platform';
import {
  BlueFluentProvider,
  MenuCloseContext,
  sheetColor,
  THEME_SLOTS,
  ThemeColorPalette,
  themeRows,
  type PickedColor,
  type ThemeColors,
} from '@blueoffice/ui';
import { createContext, useContext, useEffect, useRef, useState, type ComponentProps } from 'react';
import { Popover } from './dialogs';
import { CellPreviewContext, useCellPreview, type ShowCells } from './cellPreview';
import { SheetFontsContext, ThemeFontsContext, type ThemeFonts } from './fontBoxes';
import css from './themeColor.module.css';

/** `RRGGBB` a colour is drawn with. */
export const hexOf = (text: string): string => text.split('@')[0] ?? text;

export function colorText(c: PickedColor | null): string {
  if (!c) return '';
  const s = sheetColor(c);
  return 'rgb' in s ? s.rgb : `${c.rgb}@${s.theme},${s.tint}`;
}

export function pickedColor(text: string | null | undefined): PickedColor | null {
  if (!text) return null;
  const [rgb = '', theme] = text.split('@');
  const [index, tint] = (theme ?? '').split(',').map(Number);
  const slot = theme ? THEME_SLOTS[index ?? -1] : undefined;
  const lum = Math.round((tint ?? 0) * 100);
  return { rgb, ...(slot ? { slot, ...(lum ? { lum } : {}) } : {}) };
}

export const SheetThemeContext = createContext<ThemeColors | null>(null);

/** The root of the editor: also hands the theme colours of the workbook to its palettes, the fonts to the lists. */
export const SheetRoot = ({
  colors,
  fonts,
  themeFonts,
  showCells,
  ...root
}: ComponentProps<typeof BlueFluentProvider> & {
  colors: ThemeColors | null;
  fonts: readonly string[];
  themeFonts?: ThemeFonts | null;
  showCells: ShowCells;
}) => (
  <SheetThemeContext.Provider value={colors}>
    <CellPreviewContext.Provider value={showCells}>
      <SheetFontsContext.Provider value={fonts}>
        <ThemeFontsContext.Provider value={themeFonts ?? null}>
          <BlueFluentProvider {...root} />
        </ThemeFontsContext.Provider>
      </SheetFontsContext.Provider>
    </CellPreviewContext.Provider>
  </SheetThemeContext.Provider>
);

/** The theme colours of the open workbook; `seq` changes when another theme may be in use. */
export function useSheetTheme(host: SheetHost | undefined, seq: number): ThemeColors | null {
  const [theme, setTheme] = useState<ThemeColors | null>(null);
  useEffect(() => {
    let live = true;
    host
      ?.exec<ThemeColors | null>({ cmd: 'themeColors' })
      .then((c) => {
        // The same colours keep their object: the palettes do not draw again.
        if (live && c?.accent1)
          setTheme((old) => (JSON.stringify(old) === JSON.stringify(c) ? old : c));
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [host, seq]);
  return theme;
}

/** The palette alone, on a dialog page. */
export function SheetPalette({
  value,
  none,
  testId,
  onPick,
  preview,
}: {
  value: string | null;
  /** Without it a colour has to be chosen. */
  none?: 'automatic' | 'noColor';
  testId: string;
  onPick: (color: string) => void;
  /** The command that applies a colour, for the live preview. */
  preview?: (color: string) => SheetCommand;
}) {
  const { t } = useTranslation();
  const live = useCellPreview();
  const theme = useContext(SheetThemeContext);
  const picked = pickedColor(value);
  // The engine tells a theme colour of a cell as it is drawn: the swatch is the one that looks so.
  const same =
    picked && !picked.slot && theme
      ? themeRows(theme)
          .flat()
          .find((c) => c.rgb.toUpperCase() === picked.rgb.toUpperCase())
      : undefined;
  return (
    <ThemeColorPalette
      t={t}
      theme={theme}
      value={same ?? picked}
      none={none}
      testId={testId}
      onPick={(c) => onPick(colorText(c))}
      hover={(c) => live(preview?.(colorText(c)))}
    />
  );
}

/** A palette at a point: font, fill and tab colour. */
export function SheetColorMenu({
  x,
  y,
  value,
  none,
  onPick,
  preview,
  onClose,
}: {
  x: number;
  y: number;
  value: string | null;
  none: 'automatic' | 'noColor';
  onPick: (color: string) => void;
  preview?: (color: string) => SheetCommand;
  onClose: () => void;
}) {
  return (
    <Popover x={x} y={y} onClose={onClose} testId="color-menu">
      <MenuCloseContext.Provider value={onClose}>
        <SheetPalette
          value={value}
          none={none}
          testId="color-palette"
          preview={preview}
          onPick={(c) => {
            onPick(c);
            onClose();
          }}
        />
      </MenuCloseContext.Provider>
    </Popover>
  );
}

/** A colour box: the colour chosen and, below it, the palette. `null` = automatic / no colour. */
export function SheetColorDrop({
  value,
  onChange,
  kind = 'color',
  testId,
  label,
  mixed,
}: {
  value: string | null;
  onChange: (color: string | null) => void;
  /** `plain`: there is no automatic colour to choose. */
  kind?: 'color' | 'shading' | 'plain';
  testId: string;
  label: string;
  /** The selection has several colours: the box is empty. */
  mixed?: boolean;
}) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLSpanElement>(null);
  useEffect(() => {
    if (!open) return;
    box.current?.querySelector<HTMLElement>('[data-color][tabindex="0"]')?.focus();
    const away = (e: PointerEvent) => {
      if (!box.current?.contains(e.target as Node)) setOpen(false);
    };
    document.addEventListener('pointerdown', away, true);
    return () => document.removeEventListener('pointerdown', away, true);
  }, [open]);
  const automatic = kind === 'color';
  const hex = value ? hexOf(value) : null;
  const name = mixed
    ? ''
    : hex
      ? `#${hex}`
      : t(automatic ? 'colorPicker.automatic' : 'colorPicker.noColor');
  const close = () => {
    setOpen(false);
    box.current?.querySelector('button')?.focus();
  };
  return (
    <span
      ref={box}
      className={css.drop}
      // A press on the palette is not a press on the label around the box.
      onClick={(e) => {
        if (open) e.preventDefault();
      }}
      // Escape closes the palette, not the dialog.
      onKeyDownCapture={(e) => {
        if (!open || e.key !== 'Escape') return;
        e.preventDefault();
        e.stopPropagation();
        e.nativeEvent.stopImmediatePropagation();
        close();
      }}
    >
      <button
        type="button"
        className={css.button}
        data-testid={testId}
        data-value={value ?? ''}
        aria-label={`${label} ${name}`}
        aria-expanded={open}
        onClick={(e) => {
          e.preventDefault();
          setOpen((o) => !o);
        }}
      >
        <span
          className={css.sample}
          style={{ background: hex ? `#${hex}` : automatic && !mixed ? '#000' : 'transparent' }}
        />
        {kind !== 'plain' && <span className={css.name}>{name}</span>}
        <svg viewBox="0 0 8 5" width="8" height="5" aria-hidden="true">
          <path d="M1 1l3 3 3-3z" fill="currentColor" />
        </svg>
      </button>
      {open && (
        <span className={css.panel}>
          <MenuCloseContext.Provider value={close}>
            <SheetPalette
              value={mixed ? null : value}
              none={kind === 'plain' ? undefined : automatic ? 'automatic' : 'noColor'}
              testId={`${testId}-palette`}
              onPick={(c) => {
                onChange(c || null);
                close();
              }}
            />
          </MenuCloseContext.Provider>
        </span>
      )}
    </span>
  );
}
