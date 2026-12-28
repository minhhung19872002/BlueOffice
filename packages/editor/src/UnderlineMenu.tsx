import { useTranslation } from '@blueoffice/i18n';
import type { CharFormat } from '@blueoffice/platform';
import { Popover } from '@blueoffice/ui';
import { ChevronDown } from 'lucide-react';
import { ColorPalette } from './DocColorPalette';
import styles from './Editor.module.css';

/** Underline styles of the Home › Font › Underline drop-down (§17.18.99 ST_Underline). */
export const UNDERLINE_STYLES = [
  'single',
  'double',
  'thick',
  'dotted',
  'dash',
  'dotDash',
  'dotDotDash',
  'wave',
] as const;

/** How each style looks in the menu sample. */
const SAMPLE: Record<(typeof UNDERLINE_STYLES)[number], string> = {
  single: '1px solid',
  double: '3px double',
  thick: '2px solid',
  dotted: '2px dotted',
  dash: '1px dashed',
  dotDash: '2px dashed',
  dotDotDash: '2px dotted',
  wave: 'none',
};

/** The ▾ beside Underline: underline styles and none. */
export function UnderlineMenu({
  disabled,
  underlined = false,
  color,
  onPick,
  onMore,
}: {
  disabled: boolean;
  /** The selection is underlined: a colour keeps its style, else it adds a single line. */
  underlined?: boolean;
  /** Its colour now (absent: not known). */
  color?: string | null;
  onPick: (format: CharFormat) => void;
  /** More Underlines…: the Font dialog. */
  onMore?: () => void;
}) {
  const { t } = useTranslation();
  const label = t('underlineMenu.label');
  return (
    <Popover
      label={label}
      disabled={disabled}
      testId="underline-styles"
      className={styles.libraryTrigger}
      trigger={<ChevronDown size={12} />}
    >
      {(close) => (
        <>
          <div className={styles.menu} role="menu" aria-label={label}>
            {UNDERLINE_STYLES.map((u) => (
              <button
                key={u}
                type="button"
                role="menuitem"
                data-underline={u}
                aria-label={t(`underlineMenu.styles.${u}`)}
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => {
                  close();
                  onPick({ kind: 'advanced', patch: { underline: u } });
                }}
              >
                <span
                  className={styles.underlineSample}
                  style={{
                    borderBottom: SAMPLE[u],
                    textDecoration: u === 'wave' ? 'underline wavy' : undefined,
                  }}
                >
                  {t(`underlineMenu.styles.${u}`)}
                </span>
              </button>
            ))}
            <button
              type="button"
              role="menuitem"
              data-underline="none"
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                close();
                onPick({ kind: 'advanced', patch: { underline: '' } });
              }}
            >
              {t('underlineMenu.none')}
            </button>
            {onMore && (
              <button
                type="button"
                role="menuitem"
                data-underline="more"
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => {
                  close();
                  onMore();
                }}
              >
                {t('underlineMenu.more')}
              </button>
            )}
          </div>
          {/* Underline Color (§17.3.2.40 u@w:color): automatic or a colour. */}
          <div
            role="group"
            aria-label={t('underlineMenu.color')}
            className={styles.underlineColors}
          >
            <div className={styles.menuHeading}>{t('underlineMenu.color')}</div>
            <ColorPalette
              kind="color"
              value={color}
              testId="underline-color"
              onPick={(underlineColor) => {
                close();
                onPick({
                  kind: 'advanced',
                  patch: { underlineColor, ...(underlined ? {} : { underline: 'single' }) },
                });
              }}
            />
          </div>
        </>
      )}
    </Popover>
  );
}
