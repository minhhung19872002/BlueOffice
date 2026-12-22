import { useTranslation } from '@blueoffice/i18n';
import type { CharAdvancedPatch, CharFormat } from '@blueoffice/platform';
import { Icon, Popover } from '@blueoffice/ui';
import { ChevronDown } from 'lucide-react';
import type { CSSProperties } from 'react';
import styles from './Editor.module.css';

/** Ready-made effect sets (own combinations of w14 text effects, ECMA-376 extensions). */
export const TEXT_EFFECT_PRESETS: { id: string; patch: CharAdvancedPatch; look: CSSProperties }[] =
  [
    {
      id: 'outlineBlue',
      patch: { textOutline: { color: '2F5597', width: 0.75 }, gradient: null, glow: null },
      look: { color: '#fff', WebkitTextStroke: '1px #2F5597' },
    },
    {
      id: 'gradientSea',
      patch: { gradient: { from: '1F6FEB', to: '0EA5A4', angle: 90 }, textOutline: null },
      look: { color: '#1F6FEB' },
    },
    {
      id: 'shadowSoft',
      patch: {
        softShadow: { color: '000000', blur: 4, distance: 3, angle: 45, transparency: 60 },
      },
      look: { textShadow: '2px 2px 3px rgba(0,0,0,.45)' },
    },
    {
      id: 'glowGold',
      patch: { glow: { color: 'F2B705', radius: 5, transparency: 40 } },
      look: { textShadow: '0 0 4px #F2B705, 0 0 6px #F2B705' },
    },
    {
      id: 'reflection',
      patch: { reflection: { size: 50, transparency: 50, distance: 0 } },
      look: { WebkitBoxReflect: 'below -4px linear-gradient(transparent 40%, rgba(0,0,0,.35))' },
    },
    {
      id: 'clear',
      patch: { textOutline: null, gradient: null, softShadow: null, glow: null, reflection: null },
      look: {},
    },
  ];

const GLOW_COLORS = ['F2B705', '1F6FEB', '0EA5A4', 'D9480F', '7048E8'];

/** Home › Font › Text Effects and Typography. */
export function TextEffectsMenu({
  disabled,
  onPick,
}: {
  disabled: boolean;
  onPick: (format: CharFormat) => void;
}) {
  const { t } = useTranslation();
  const label = t('textEffects.label');
  const apply = (patch: CharAdvancedPatch, close: () => void) => {
    close();
    onPick({ kind: 'advanced', patch });
  };
  const row = (
    key: string,
    entries: { id: string; label: string; patch: CharAdvancedPatch; swatch?: string }[],
    close: () => void,
  ) => (
    <div role="group" aria-label={t(`textEffects.${key}`)}>
      <div className={styles.menuHeading}>{t(`textEffects.${key}`)}</div>
      <div className={styles.effectsRow}>
        {entries.map((e) => (
          <button
            key={e.id}
            type="button"
            role="menuitem"
            data-effect={`${key}-${e.id}`}
            aria-label={e.label}
            title={e.label}
            onMouseDown={(ev) => ev.preventDefault()}
            onClick={() => apply(e.patch, close)}
          >
            {e.swatch ? (
              <span className={styles.effectsSwatch} style={{ background: `#${e.swatch}` }} />
            ) : (
              e.label
            )}
          </button>
        ))}
      </div>
    </div>
  );
  return (
    <Popover
      label={label}
      disabled={disabled}
      testId="text-effects"
      trigger={
        <>
          <Icon name="format.textEffects" size={16} />
          <ChevronDown size={12} />
        </>
      }
    >
      {(close) => (
        <div className={styles.menu} role="menu" aria-label={label}>
          <div className={styles.effectsGrid}>
            {TEXT_EFFECT_PRESETS.map((p) => (
              <button
                key={p.id}
                type="button"
                role="menuitem"
                data-effect={`preset-${p.id}`}
                aria-label={t(`textEffects.presets.${p.id}`)}
                title={t(`textEffects.presets.${p.id}`)}
                onMouseDown={(ev) => ev.preventDefault()}
                onClick={() => apply(p.patch, close)}
              >
                <span className={styles.effectsSample} style={p.look}>
                  A
                </span>
              </button>
            ))}
          </div>
          {row(
            'outline',
            [
              { id: 'none', label: t('textEffects.none'), patch: { textOutline: null } },
              ...['000000', '2F5597', 'C00000'].map((c) => ({
                id: c,
                label: `#${c}`,
                swatch: c,
                patch: { textOutline: { color: c, width: 0.75 } },
              })),
            ],
            close,
          )}
          {row(
            'shadow',
            [
              {
                id: 'none',
                label: t('textEffects.none'),
                patch: { softShadow: null, shadow: false },
              },
              {
                id: 'outer',
                label: t('textEffects.outer'),
                patch: {
                  softShadow: {
                    color: '000000',
                    blur: 4,
                    distance: 3,
                    angle: 45,
                    transparency: 60,
                  },
                },
              },
            ],
            close,
          )}
          {row(
            'reflection',
            [
              { id: 'none', label: t('textEffects.none'), patch: { reflection: null } },
              ...(
                [
                  ['tight', 25],
                  ['half', 50],
                  ['full', 90],
                ] as const
              ).map(([id, size]) => ({
                id,
                label: t(`textEffects.${id}`),
                patch: { reflection: { size, transparency: 50, distance: 0 } },
              })),
            ],
            close,
          )}
          {row(
            'glow',
            [
              { id: 'none', label: t('textEffects.none'), patch: { glow: null } },
              ...GLOW_COLORS.map((c) => ({
                id: c,
                label: `#${c}`,
                swatch: c,
                patch: { glow: { color: c, radius: 5, transparency: 40 } },
              })),
            ],
            close,
          )}
          {row(
            'numberStyles',
            (['default', 'lining', 'oldStyle'] as const).map((n) => ({
              id: n,
              label: t(`textEffects.numForms.${n}`),
              patch: { numForm: n },
            })),
            close,
          )}
          {row(
            'ligatures',
            (['none', 'standard', 'all'] as const).map((l) => ({
              id: l,
              label: t(`textEffects.ligatureKinds.${l}`),
              patch: { ligatures: l },
            })),
            close,
          )}
          {row(
            'stylisticSets',
            [0, 1, 2, 3, 4, 5].map((n) => ({
              id: String(n),
              label: n === 0 ? t('textEffects.none') : String(n),
              patch: { stylisticSet: n },
            })),
            close,
          )}
        </div>
      )}
    </Popover>
  );
}
