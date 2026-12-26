import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, FontChoice, FormatState } from '@blueoffice/platform';
import { Icon, Popover } from '@blueoffice/ui';
import { ChevronDown } from 'lucide-react';
import { useRef, useState, type HTMLAttributes } from 'react';
import { useStore } from 'zustand';
import { createStore } from 'zustand/vanilla';
import { ColorPalette, cssColor, type ColorKind } from './DocColorPalette';
import styles from './Editor.module.css';

type Run = (cmd: EditCommand) => Promise<unknown>;

/** Sizes offered by the size box (points); any other value can be typed. */
export const FONT_SIZES = [8, 9, 10, 10.5, 11, 12, 13, 14, 16, 18, 20, 22, 24, 26, 28, 36, 48, 72];

/**
 * Grow / Shrink Font (Ctrl+Shift+> / <): the next size of the list, past 72 pt by 10 pt (up to
 * 1638 pt, §17.3.2.38 sz), below 8 pt by 1 pt (down to 1 pt).
 */
export function nextFontSize(points: number, dir: 1 | -1): number {
  const last = FONT_SIZES[FONT_SIZES.length - 1] ?? 72;
  const first = FONT_SIZES[0] ?? 8;
  if (dir > 0) {
    if (points >= last) return Math.min(1638, Math.floor(points / 10) * 10 + 10);
    return FONT_SIZES.find((s) => s > points) ?? last;
  }
  if (points > last) return Math.max(last, Math.ceil(points / 10) * 10 - 10);
  if (points <= first) return Math.max(1, Math.ceil(points) - 1);
  return [...FONT_SIZES].reverse().find((s) => s < points) ?? first;
}

/**
 * Font family list: loaded families plus substituted names. As in the desktop word processor,
 * the box and the list show the font's own name; a substitute (e.g. Tinos for Times New Roman)
 * is told in the tooltip.
 */
export function FontFamilyPicker({
  format,
  fonts,
  run,
  disabled,
  onDone,
  testId = 'font-family',
}: {
  format: FormatState | null | undefined;
  fonts: FontChoice[];
  run: Run;
  disabled: boolean;
  onDone: () => void;
  testId?: string;
}) {
  const { t } = useTranslation();
  const current = format?.font ?? '';
  const known = fonts.some((f) => f.name === current);
  const substituted = (f: FontChoice) =>
    !f.available && f.substitute
      ? t('font.substitute', { name: f.name, substitute: f.substitute })
      : undefined;
  const shown = fonts.find((f) => f.name === current);
  const note = shown ? substituted(shown) : undefined;
  return (
    <select
      className={styles.fontFamily}
      data-testid={testId}
      aria-label={t('font.family')}
      title={note ? `${t('font.family')}: ${note}` : t('font.family')}
      disabled={disabled}
      value={current}
      onChange={(e) => {
        void run({ cmd: 'formatText', format: { kind: 'font', name: e.target.value } }).then(
          onDone,
        );
      }}
    >
      {!known && <option value={current}>{current || t('font.default')}</option>}
      {fonts.map((f) => (
        <option key={f.name} value={f.name} title={substituted(f)}>
          {f.name}
        </option>
      ))}
    </select>
  );
}

/** Size combobox: list of common sizes, any typed value 1–1638 pt (§17.3.2.38 sz). */
export function FontSizeBox({
  format,
  run,
  disabled,
  onDone,
  testId = 'font-size',
}: {
  format: FormatState | null | undefined;
  run: Run;
  disabled: boolean;
  onDone: () => void;
  testId?: string;
}) {
  const { t } = useTranslation();
  const size = format?.sizeHalfPoints != null ? format.sizeHalfPoints / 2 : null;
  const shown = size != null ? String(size) : '';
  // Text being typed; the selection's size otherwise.
  const [edit, setEdit] = useState<string | null>(null);
  // Still to be applied when the box loses the keyboard.
  const typing = useRef(false);
  const text = edit ?? shown;
  const apply = (value: string): Promise<unknown> | undefined => {
    setEdit(null);
    typing.current = false;
    const v = Number(value.replace(',', '.'));
    if (!Number.isFinite(v) || v < 1 || v > 1638) return undefined;
    return run({ cmd: 'formatText', format: { kind: 'size', halfPoints: Math.round(v * 2) } });
  };
  return (
    <span className={styles.fontSizeBox}>
      <input
        className={styles.fontSize}
        data-testid={testId}
        aria-label={t('font.size')}
        title={t('font.size')}
        inputMode="decimal"
        disabled={disabled}
        value={text}
        onChange={(e) => {
          typing.current = true;
          setEdit(e.target.value);
        }}
        onKeyDown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            // From the box itself: the state may be one drawing behind the keys.
            void apply(e.currentTarget.value);
            // The keys pressed next are for the text, not for the box.
            onDone();
          }
          if (e.key === 'Escape') {
            // The focus moves before the text is dropped: the blur must not apply it.
            typing.current = false;
            setEdit(null);
            onDone();
          }
        }}
        onBlur={() => {
          if (typing.current && edit !== null && edit !== shown) void apply(edit)?.then(onDone);
          else setEdit(null);
        }}
      />
      <Popover
        label={t('font.sizes')}
        disabled={disabled}
        testId={`${testId}-list`}
        className={styles.fontSizeArrow}
        panelClassName={styles.fontSizeList}
        trigger={<ChevronDown size={12} />}
      >
        {(close) =>
          FONT_SIZES.map((s) => (
            <button
              key={s}
              type="button"
              data-size={s}
              aria-pressed={s === size}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                close();
                void apply(String(s))?.then(onDone);
              }}
            >
              {s}
            </button>
          ))
        }
      </Popover>
    </span>
  );
}

/** The colour each button applies: the last one picked with it (`null`: automatic / none). */
const lastColors = createStore<Record<ColorKind, string | null>>(() => ({
  color: 'FF0000',
  highlight: 'FFFF00',
  shading: null,
}));

/**
 * A colour split button: the icon, underlined with the last colour picked, applies that colour;
 * the arrow opens the palette.
 */
export function ColorPicker({
  kind,
  value,
  onPick,
  disabled,
  label,
  testId,
}: {
  /** `color` = text, `highlight` = §17.18.40 names, `shading` = cell / paragraph fill. */
  kind: ColorKind;
  value: string | null | undefined;
  onPick: (hex: string | null) => void;
  disabled: boolean;
  label: string;
  testId: string;
}) {
  const { t } = useTranslation();
  const last = useStore(lastColors, (s) => s[kind]);
  const icon =
    kind === 'color'
      ? 'format.fontColor'
      : kind === 'highlight'
        ? 'format.highlighter'
        : 'format.shading';
  return (
    <>
      <button
        type="button"
        className={styles.colorApply}
        aria-label={label}
        title={label}
        aria-disabled={disabled}
        data-testid={`${testId}-apply`}
        onMouseDown={(e) => e.preventDefault()}
        onClick={() => {
          if (!disabled) onPick(last);
        }}
      >
        <span className={styles.colorIcon}>
          <Icon name={icon} size={16} />
          <span
            className={styles.colorBar}
            style={{
              background: cssColor(last, kind === 'color' ? 'var(--bo-text)' : 'transparent'),
            }}
          />
        </span>
      </button>
      <Popover
        label={t('font.colorMenu', { name: label })}
        disabled={disabled}
        testId={testId}
        className={styles.libraryTrigger}
        trigger={<ChevronDown size={12} />}
      >
        {(close) => (
          <ColorPalette
            kind={kind}
            value={value}
            testId={testId}
            onPick={(hex) => {
              close();
              lastColors.setState({ [kind]: hex });
              onPick(hex);
            }}
          />
        )}
      </Popover>
    </>
  );
}

const LINE_CHOICES = [240, 276, 360, 480, 600, 720];
const SPACE_CHOICES = [0, 6, 12, 18, 24];

/** Line spacing and paragraph spacing (§17.3.1.33 spacing). */
export function SpacingMenu({
  format,
  run,
  disabled,
  onDone,
}: {
  format: FormatState | null | undefined;
  run: Run;
  disabled: boolean;
  onDone: () => void;
}) {
  const { t, i18n } = useTranslation();
  const line = format?.lineSpacing;
  const num = (v: number) => v.toLocaleString(i18n.language, { maximumFractionDigits: 2 });
  const choose = (cmd: EditCommand, close: () => void) => {
    close();
    void run(cmd).then(onDone);
  };
  return (
    <Popover
      label={t('font.lineSpacing')}
      disabled={disabled}
      testId="line-spacing"
      trigger={
        <>
          <Icon name="format.spacing" size={16} />
          <ChevronDown size={12} />
        </>
      }
    >
      {(close) => (
        // A menu of radio items in labelled groups (WAI-ARIA menu pattern): the visible
        // titles name the groups, so they are hidden from the accessibility tree.
        <div className={styles.menu} role="menu" aria-label={t('font.lineSpacing')}>
          <div className={styles.menuTitle} aria-hidden="true">
            {t('font.lineSpacing')}
          </div>
          <div role="group" aria-label={t('font.lineSpacing')}>
            {LINE_CHOICES.map((v) => (
              <button
                key={v}
                type="button"
                role="menuitemradio"
                aria-checked={line?.rule === 'auto' && line.value === v}
                data-line={v}
                onMouseDown={(e) => e.preventDefault()}
                onClick={() =>
                  choose(
                    {
                      cmd: 'formatParagraph',
                      format: { kind: 'lineSpacingRule', rule: 'auto', value: v },
                    },
                    close,
                  )
                }
              >
                {num(v / 240)}
              </button>
            ))}
          </div>
          {line && line.rule !== 'auto' && (
            <div className={styles.menuNote} role="none">
              {t(line.rule === 'exact' ? 'font.lineExact' : 'font.lineAtLeast', {
                value: num(line.value / 20),
              })}
            </div>
          )}
          {(['spaceBefore', 'spaceAfter'] as const).map((k) => (
            <div key={k} role="group" aria-label={t(`font.${k}`)}>
              <div className={styles.menuTitle} aria-hidden="true">
                {t(`font.${k}`)}
              </div>
              <div className={styles.menuRow} role="none">
                {SPACE_CHOICES.map((pt) => (
                  <button
                    key={pt}
                    type="button"
                    role="menuitemradio"
                    aria-checked={(format?.[k] ?? 0) === pt * 20}
                    data-space={`${k}-${pt}`}
                    onMouseDown={(e) => e.preventDefault()}
                    onClick={() =>
                      choose({ cmd: 'formatParagraph', format: { kind: k, twips: pt * 20 } }, close)
                    }
                  >
                    {t('font.points', { value: pt })}
                  </button>
                ))}
              </div>
            </div>
          ))}
        </div>
      )}
    </Popover>
  );
}
