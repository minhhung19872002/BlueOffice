/**
 * The font name and size boxes of the Home tab: any value can be typed, the list under the box
 * shows the choice on the selected cells while the pointer or the arrow keys rest on it.
 */
import { useTranslation } from '@blueoffice/i18n';
import type { SheetCommand, SheetHost, StylePatch, WorkbookThemes } from '@blueoffice/platform';
import { Icon } from '@blueoffice/ui';
import { createContext, Fragment, useContext, useEffect, useId, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { CellPreviewContext } from './cellPreview';
import css from './fontBoxes.module.css';
import { SHEET_FONT_SIZES, SHEET_FONTS } from './homeFormat';

/** The fonts the lists offer: those the engine has, then common names. */
export const SheetFontsContext = createContext<readonly string[]>(SHEET_FONTS);

/** The fonts of the theme: they head the lists, and what is set in one follows the theme. */
export interface ThemeFonts {
  major: string;
  minor: string;
}
export const ThemeFontsContext = createContext<ThemeFonts | null>(null);

/** The theme fonts of the open workbook; `seq` changes when another theme may be in use. */
export function useThemeFonts(host: SheetHost | undefined, seq: number): ThemeFonts | null {
  const [fonts, setFonts] = useState<ThemeFonts | null>(null);
  useEffect(() => {
    let live = true;
    host
      ?.exec<WorkbookThemes>({ cmd: 'workbookThemes' })
      .then((r) => {
        const { major, minor } = r?.current ?? {};
        if (!live || !major || !minor) return;
        setFonts((old) => (old?.major === major && old.minor === minor ? old : { major, minor }));
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [host, seq]);
  return fonts;
}

/** The entries of the theme fonts, `Name (Body)`, and what an entry or a typed name sets. */
export function useThemeFontNames(): {
  names: readonly string[];
  patch: (typed: string) => Pick<StylePatch, 'fontName' | 'fontScheme'>;
} {
  const { t } = useTranslation();
  const theme = useContext(ThemeFontsContext);
  if (!theme) return { names: [], patch: (fontName) => ({ fontName }) };
  const names = [
    t('sheetEditor.themeFont.major', { font: theme.major }),
    t('sheetEditor.themeFont.minor', { font: theme.minor }),
  ];
  return {
    names,
    patch: (typed) => {
      const at = names.findIndex((n) => n.toLowerCase() === typed.trim().toLowerCase());
      if (at < 0) return { fontName: typed };
      return at === 0
        ? { fontName: theme.major, fontScheme: 'major' }
        : { fontName: theme.minor, fontScheme: 'minor' };
    },
  };
}

export function useSheetFonts(host: SheetHost | undefined): readonly string[] {
  const [fonts, setFonts] = useState<readonly string[]>(SHEET_FONTS);
  useEffect(() => {
    let live = true;
    host
      ?.exec<{ name: string }[]>({ cmd: 'fontList' })
      .then((l) => {
        if (!live || !Array.isArray(l) || !l.length) return;
        const names = new Set([...l.map((f) => f.name), ...SHEET_FONTS]);
        setFonts([...names].sort((a, b) => a.localeCompare(b)));
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [host]);
  return fonts;
}

interface BoxProps<V> {
  value: V;
  disabled?: boolean;
  /** The command that applies a choice, for the live preview. */
  preview?: (value: NonNullable<V>) => SheetCommand | null;
  onApply: (value: NonNullable<V>) => void;
  /** The keyboard goes back to the cells. */
  onDone: () => void;
}

/** Items a page key goes over, and the most the list shows at once. */
const PAGE = 12;

function ComboBox({
  value,
  list,
  label,
  testId,
  width,
  disabled,
  valid,
  ownFont,
  headings,
  preview,
  onApply,
  onDone,
}: {
  value: string;
  list: readonly string[];
  /** Titles in the list, by the place of the choice under them. */
  headings?: Readonly<Record<number, string>>;
  label: string;
  testId: string;
  width: number;
  disabled?: boolean;
  valid: (v: string) => boolean;
  /** Each choice is written in the font it names. */
  ownFont?: (v: string) => string;
  preview?: (v: string) => SheetCommand | null;
  onApply: (v: string) => void;
  onDone: () => void;
}) {
  const show = useContext(CellPreviewContext);
  const id = useId();
  const box = useRef<HTMLSpanElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const items = useRef<HTMLDivElement>(null);
  // Text being typed; the active cell's value otherwise.
  const [edit, setEdit] = useState<string | null>(null);
  const [open, setOpen] = useState<{ x: number; y: number; at: number; root: Element } | null>(
    null,
  );
  const shown = useRef(false);
  const text = edit ?? value;

  const look = (v: string | null) => {
    const cmd = v !== null && v !== value ? preview?.(v) : null;
    if (!cmd && !shown.current) return;
    shown.current = !!cmd;
    show?.(cmd ?? null);
  };
  const close = () => {
    setOpen(null);
    look(null);
  };
  const apply = (v: string) => {
    close();
    setEdit(null);
    if (valid(v) && v.trim() !== value) onApply(v.trim());
    onDone();
  };
  const indexOf = (v: string) => list.findIndex((x) => x.toLowerCase() === v.toLowerCase());
  const unfold = () => {
    const el = box.current;
    if (!el) return;
    const r = el.getBoundingClientRect();
    const root = el.closest('.bo-root') ?? document.body;
    setOpen({ x: r.left, y: r.bottom, at: indexOf(text), root });
  };
  const go = (at: number) => {
    const next = Math.max(0, Math.min(list.length - 1, at));
    if (open) setOpen({ ...open, at: next });
    setEdit(list[next] ?? null);
    look(list[next] ?? null);
  };

  // The preview does not outlive the box.
  useEffect(
    () => () => {
      if (shown.current) show?.(null);
    },
    [show],
  );
  const at = open?.at;
  useEffect(() => {
    if (at === undefined || at < 0) return;
    items.current?.querySelectorAll('[role=option]')[at]?.scrollIntoView({ block: 'nearest' });
  }, [at]);

  const steps: Record<string, number> = {
    ArrowDown: 1,
    ArrowUp: -1,
    PageDown: PAGE,
    PageUp: -PAGE,
  };
  return (
    <span ref={box} className={css.box} style={{ width }} data-disabled={disabled || undefined}>
      <input
        ref={input}
        role="combobox"
        aria-expanded={!!open}
        aria-controls={open ? id : undefined}
        aria-activedescendant={open && open.at >= 0 ? `${id}-${String(open.at)}` : undefined}
        aria-autocomplete="none"
        autoComplete="off"
        spellCheck={false}
        data-testid={testId}
        aria-label={label}
        title={label}
        disabled={disabled}
        value={text}
        onFocus={(e) => e.currentTarget.select()}
        onChange={(e) => {
          const v = e.target.value;
          setEdit(v);
          if (open) setOpen({ ...open, at: indexOf(v) });
        }}
        onKeyDown={(e) => {
          const by = steps[e.key];
          if (e.key === 'Enter') {
            e.preventDefault();
            // From the box itself: the state may be one drawing behind the keys.
            apply(e.currentTarget.value);
          } else if (e.key === 'Escape') {
            e.preventDefault();
            e.stopPropagation();
            const was = open;
            close();
            setEdit(null);
            if (!was) onDone();
          } else if (e.key === 'F4' || (e.altKey && by)) {
            e.preventDefault();
            if (open) close();
            else unfold();
          } else if (by) {
            e.preventDefault();
            if (!open) unfold();
            else go(open.at < 0 ? 0 : open.at + by);
          }
        }}
        onBlur={() => {
          close();
          setEdit(null);
        }}
      />
      <button
        type="button"
        tabIndex={-1}
        aria-hidden="true"
        data-testid={`${testId}-open`}
        disabled={disabled}
        // The box keeps the keyboard.
        onMouseDown={(e) => {
          e.preventDefault();
          if (open) {
            close();
            return;
          }
          input.current?.focus();
          unfold();
        }}
      >
        <Icon name="ui.menuArrow" size={16} />
      </button>
      {open &&
        createPortal(
          <div
            ref={items}
            id={id}
            role="listbox"
            aria-label={label}
            className={css.list}
            data-testid={`${testId}-list`}
            style={{ left: open.x, top: open.y, minWidth: ownFont ? 240 : width }}
            onMouseDown={(e) => e.preventDefault()}
            onMouseLeave={() => look(null)}
          >
            {list.map((v, i) => (
              <Fragment key={v}>
                {headings?.[i] && (
                  <div role="presentation" className={css.heading}>
                    {headings[i]}
                  </div>
                )}
                <div
                  id={`${id}-${String(i)}`}
                  role="option"
                  aria-selected={i === open.at}
                  data-value={v}
                  style={ownFont ? { fontFamily: `"${ownFont(v)}", inherit` } : undefined}
                  onMouseEnter={() => look(v)}
                  onClick={() => apply(v)}
                >
                  {v}
                </div>
              </Fragment>
            ))}
          </div>,
          open.root,
        )}
    </span>
  );
}

/** Font name of the active cell; any name can be typed (§18.8.22 font name). */
export function FontNameBox({
  preview,
  onApply,
  ...props
}: Omit<BoxProps<string>, 'preview' | 'onApply'> & {
  preview?: (patch: StylePatch) => SheetCommand | null;
  onApply: (patch: StylePatch) => void;
}) {
  const { t } = useTranslation();
  const fonts = useContext(SheetFontsContext);
  const { names, patch } = useThemeFontNames();
  return (
    <ComboBox
      {...props}
      ownFont={(v) => patch(v).fontName ?? v}
      list={[...names, ...fonts]}
      headings={
        names.length
          ? { 0: t('sheetEditor.themeFont.theme'), [names.length]: t('sheetEditor.themeFont.all') }
          : undefined
      }
      preview={preview && ((v) => preview(patch(v)))}
      onApply={(v) => onApply(patch(v))}
      label={t('sheetEditor.fontName')}
      testId="sheet-font-name"
      width={125}
      valid={(v) => v.trim().length > 0}
    />
  );
}

const sizeOf = (v: string) => Math.round(Number(v.replace(',', '.')) * 2) / 2;
const SIZES = SHEET_FONT_SIZES.map(String);

/** Font size of the active cell; any size 1–409 pt can be typed (§18.8.38 sz). */
export function FontSizeBox({ value, preview, onApply, ...props }: BoxProps<number | null>) {
  const { t } = useTranslation();
  return (
    <ComboBox
      {...props}
      value={value === null ? '' : String(value)}
      list={SIZES}
      label={t('sheetEditor.fontSizeBox')}
      testId="sheet-font-size"
      width={59}
      valid={(v) => v.trim() !== '' && sizeOf(v) >= 1 && sizeOf(v) <= 409}
      preview={preview && ((v) => preview(sizeOf(v)))}
      onApply={(v) => onApply(sizeOf(v))}
    />
  );
}
