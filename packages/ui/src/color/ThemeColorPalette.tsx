import { useContext, useId, useMemo, type HTMLAttributes, type KeyboardEvent } from 'react';
import { MenuCloseContext } from '../Popover';
import styles from './color.module.css';
import {
  STANDARD_COLORS,
  colorId,
  colorName,
  sameColor,
  themeRows,
  type PickedColor,
  type ThemeColors,
  type Translate,
} from './colorModel';
import { addRecentColor, requestMoreColors, useRecentColors } from './colorState';

export interface ThemeColorPaletteProps {
  /** Translator of the editor; the texts are under `colorPicker` in the locale files. */
  t: Translate;
  /** Colours of the document's theme; null while loading, absent for a palette without them. */
  theme?: ThemeColors | null;
  /** The colour in use: its swatch is marked. */
  value?: PickedColor | null;
  /** `null` = the choice without a colour (`none`). */
  onPick: (c: PickedColor | null) => void;
  /** The choice without a colour: automatic (above the colours) or no colour (below). */
  none?: 'automatic' | 'noColor';
  /** Fixed colours under those of the theme. */
  standard?: readonly string[];
  /** Colours in a row (ten, like the theme's). */
  columns?: number;
  /** Offer recent colours and More Colors (default). */
  more?: boolean;
  testId?: string;
  /** Handlers of a swatch that previews its colour in the document. */
  hover?: (c: PickedColor | null) => HTMLAttributes<HTMLButtonElement>;
}

/** Left, right, Home and End walk a row; up and down go to the nearest colour of the next. */
function moveInPalette(e: KeyboardEvent<HTMLElement>) {
  if (e.ctrlKey || e.altKey || e.metaKey) return;
  const key = e.key;
  if (!/^(Arrow(Left|Right|Up|Down)|Home|End)$/.test(key)) return;
  const at = (e.target as HTMLElement).closest<HTMLElement>('[data-row]');
  if (!at) return;
  // Keys of the palette are neither the menu's nor the document's.
  e.preventDefault();
  e.stopPropagation();
  const all = [...e.currentTarget.querySelectorAll<HTMLElement>('[data-row]')];
  const row = all.filter((b) => b.dataset.row === at.dataset.row);
  const i = row.indexOf(at);
  let to: HTMLElement | undefined;
  if (key === 'Home') to = row[0];
  else if (key === 'End') to = row[row.length - 1];
  else if (key === 'ArrowLeft') to = row[(i - 1 + row.length) % row.length];
  else if (key === 'ArrowRight') to = row[(i + 1) % row.length];
  else {
    const rows = [...new Set(all.map((b) => b.dataset.row))];
    const step = key === 'ArrowDown' ? 1 : -1;
    const next = rows[(rows.indexOf(at.dataset.row) + step + rows.length) % rows.length];
    const col = Number(at.dataset.col);
    to = all
      .filter((b) => b.dataset.row === next)
      .reduce<HTMLElement | undefined>(
        (best, b) =>
          !best || Math.abs(Number(b.dataset.col) - col) < Math.abs(Number(best.dataset.col) - col)
            ? b
            : best,
        undefined,
      );
  }
  to?.focus();
}

/**
 * The colours of a menu: the theme's with their lighter and darker variants, standard and recent
 * ones, none, and More Colors… One stop for the Tab key; arrows move between the colours.
 */
export function ThemeColorPalette({
  t,
  theme,
  value,
  onPick,
  none,
  standard = STANDARD_COLORS,
  columns = 10,
  more = true,
  testId,
  hover,
}: ThemeColorPaletteProps) {
  const recent = useRecentColors();
  const closeMenu = useContext(MenuCloseContext);
  const ids = useId();
  const rows = useMemo(() => (theme ? themeRows(theme) : []), [theme]);
  const fixed: PickedColor[] = standard.map((rgb) => ({ rgb }));
  const recents: PickedColor[] = more ? recent.map((rgb) => ({ rgb })) : [];
  const chosen = (c: PickedColor) => !!value && sameColor(c, value);
  // The Tab key stops at the colour in use, else at the first entry.
  const all = [...rows.flat(), ...fixed, ...recents];
  const inUse = all.find(chosen);
  const stop = inUse ?? (none && (value === null || none === 'automatic') ? none : all[0]);

  const swatch = (c: PickedColor, row: string, col: number) => {
    const name = colorName(c, t);
    const label = c.slot ? name : t('colorPicker.withCode', { name, code: `#${c.rgb}` });
    const on = chosen(c);
    return (
      <button
        key={`${row}-${colorId(c)}`}
        type="button"
        className={styles.swatch}
        data-row={row}
        data-col={col}
        data-color={colorId(c)}
        aria-label={label}
        aria-pressed={on}
        title={label}
        tabIndex={stop === c ? 0 : -1}
        style={{ background: `#${c.rgb}` }}
        onClick={() => onPick(c)}
        {...hover?.(c)}
      />
    );
  };
  const wide = (kind: 'automatic' | 'noColor') => (
    <button
      type="button"
      className={styles.wide}
      data-row={kind}
      data-col={0}
      data-color="auto"
      aria-pressed={value === null}
      tabIndex={stop === kind ? 0 : -1}
      onClick={() => onPick(null)}
      {...hover?.(null)}
    >
      <span className={styles.none} data-kind={kind} aria-hidden="true" />
      {t(`colorPicker.${kind}`)}
    </button>
  );
  const grid = (name: string, title: string, colors: PickedColor[]) => (
    <div role="group" aria-labelledby={`${ids}-${name}`}>
      <div id={`${ids}-${name}`} className={styles.heading}>
        {title}
      </div>
      <div
        className={styles.row}
        style={{ gridTemplateColumns: `repeat(${columns}, max-content)` }}
      >
        {colors.map((c, i) => swatch(c, `${name}${Math.floor(i / columns)}`, i % columns))}
      </div>
    </div>
  );
  return (
    <div
      className={styles.palette}
      data-testid={testId}
      onKeyDown={moveInPalette}
      // The text being edited keeps the focus.
      onMouseDown={(e) => e.preventDefault()}
    >
      {none === 'automatic' && wide('automatic')}
      {theme !== undefined && (
        <div role="group" aria-labelledby={`${ids}-theme`} className={styles.theme}>
          <div id={`${ids}-theme`} className={styles.heading}>
            {t('colorPicker.themeColors')}
          </div>
          {rows.map((row, r) => (
            <div key={r} className={styles.row} data-first={r === 0 || undefined}>
              {row.map((c, i) => swatch(c, `theme${r}`, i))}
            </div>
          ))}
        </div>
      )}
      {fixed.length > 0 && grid('standard', t('colorPicker.standardColors'), fixed)}
      {recents.length > 0 && grid('recent', t('colorPicker.recentColors'), recents)}
      {none === 'noColor' && wide('noColor')}
      {more && (
        <button
          type="button"
          className={styles.wide}
          data-row="more"
          data-col={0}
          data-testid={testId ? `${testId}-more` : undefined}
          aria-haspopup="dialog"
          tabIndex={-1}
          onClick={() => {
            // The dialog comes once the menu has given the focus back: it returns it there.
            closeMenu?.();
            setTimeout(() =>
              requestMoreColors({
                current: value?.rgb ?? null,
                onPick: (rgb) => {
                  addRecentColor(rgb);
                  onPick({ rgb });
                },
              }),
            );
          }}
        >
          <span className={styles.wheel} aria-hidden="true" />
          {t('colorPicker.moreColors')}
        </button>
      )}
    </div>
  );
}
