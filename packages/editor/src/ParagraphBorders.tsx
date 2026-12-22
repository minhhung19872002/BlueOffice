import { useTranslation } from '@blueoffice/i18n';
import type { ParaFormat } from '@blueoffice/platform';
import { Icon as SetIcon, Popover } from '@blueoffice/ui';
import {
  ChevronDown,
  Minus,
  PanelBottom,
  PanelLeft,
  PanelRight,
  PanelTop,
  Rows2,
  Square,
  SquareDashed,
  Grid2x2,
} from 'lucide-react';
import styles from './Editor.module.css';

/** Paragraph border presets (ECMA-376 Part 1, §17.3.1.24 pBdr). */
export const PARAGRAPH_BORDER_PRESETS = [
  'bottom',
  'top',
  'left',
  'right',
  'none',
  'all',
  'outside',
  'inside',
] as const;
export type ParagraphBorderPreset = (typeof PARAGRAPH_BORDER_PRESETS)[number];

const ICONS: Record<ParagraphBorderPreset, typeof Square> = {
  bottom: PanelBottom,
  top: PanelTop,
  left: PanelLeft,
  right: PanelRight,
  none: SquareDashed,
  all: Grid2x2,
  outside: Square,
  inside: Rows2,
};

/** The Home › Paragraph borders drop-down: the presets of the selected paragraphs' borders. */
export function ParagraphBordersMenu({
  disabled,
  onPick,
  onBordersDialog,
  onHorizontalLine,
}: {
  disabled: boolean;
  onPick: (format: ParaFormat) => void;
  /** Opens the exact borders and shading settings. */
  onBordersDialog?: () => void;
  /** Inserts a horizontal line at the caret. */
  onHorizontalLine?: () => void;
}) {
  const { t } = useTranslation();
  return (
    <Popover
      label={t('commands.format.borders')}
      disabled={disabled}
      testId="paragraph-borders"
      trigger={
        <>
          <SetIcon name="format.bottomBorder" size={16} />
          <ChevronDown size={12} />
        </>
      }
    >
      {(close) => (
        <div className={styles.menu} role="menu" aria-label={t('commands.format.borders')}>
          {PARAGRAPH_BORDER_PRESETS.map((preset) => {
            const Icon = ICONS[preset];
            return (
              <button
                key={preset}
                type="button"
                role="menuitem"
                data-border={preset}
                onMouseDown={(e) => e.preventDefault()}
                onClick={() => {
                  close();
                  onPick({ kind: 'borders', preset });
                }}
              >
                <Icon size={16} aria-hidden="true" />
                {t(`paragraphBorders.${preset}`)}
              </button>
            );
          })}
          {onHorizontalLine && (
            <button
              type="button"
              role="menuitem"
              data-border="horizontalLine"
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                close();
                onHorizontalLine();
              }}
            >
              <Minus size={16} aria-hidden="true" />
              {t('paragraphBorders.horizontalLine')}
            </button>
          )}
          {onBordersDialog && (
            <button
              type="button"
              role="menuitem"
              data-border="dialog"
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                close();
                onBordersDialog();
              }}
            >
              <Square size={16} aria-hidden="true" />
              {t('paragraphBorders.dialog')}
            </button>
          )}
        </div>
      )}
    </Popover>
  );
}
