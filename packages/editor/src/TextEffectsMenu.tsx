import { useTranslation } from '@blueoffice/i18n';
import type { CharAdvancedPatch, EditCommand, ShadowSpec } from '@blueoffice/platform';
import { Icon, Popover } from '@blueoffice/ui';
import { ChevronDown } from 'lucide-react';
import { useState, type CSSProperties, type ReactNode } from 'react';
import { BORDER_WEIGHTS } from './PictureStyles';
import { gridKeys } from './shapeFormat/gridKeys';
import { TEXT_GLOWS, TEXT_REFLECTIONS, TEXT_SHADOWS, WORDART_LOOKS } from './shapeFormat/looks';
import { Choice, Grid, Palette, Parts, Sample, wordArtLook } from './shapeFormat/panels';
import shape from './shapeFormat/shapeFormat.module.css';
import styles from './Editor.module.css';

type Look = (typeof WORDART_LOOKS)[number];

/** The styles of WordArt and three more: five a row, as in the reference's gallery. */
export const TEXT_LOOKS: Look[] = [
  ...WORDART_LOOKS,
  { id: 'greenReflection', fill: '70AD47', reflection: true },
  { id: 'greyWhiteLine', fill: '7F7F7F', line: ['FFFFFF', 0.5], shadow: true },
  { id: 'navyBlueGlow', fill: '1F3864', glow: '5B9BD5' },
];

/** Every effect a style of the gallery decides about. */
const NO_EFFECTS: CharAdvancedPatch = {
  textOutline: null,
  gradient: null,
  softShadow: null,
  shadow: false,
  glow: null,
  reflection: null,
};

/** (blur pt, distance pt, angle, transparency %) of `TEXT_SHADOWS`, as in the engine. */
const SHADOWS: Record<(typeof TEXT_SHADOWS)[number][0], [number, number, number, number]> = {
  offsetBottomRight: [4, 3, 45, 60],
  offsetBottom: [4, 3, 90, 60],
  offsetRight: [4, 3, 0, 60],
  offsetCenter: [5, 0, 0, 60],
  offsetTopLeft: [4, 3, 225, 60],
  perspective: [6, 8, 60, 70],
};
const shadowOf = (preset: keyof typeof SHADOWS): ShadowSpec => {
  const [blur, distance, angle, transparency] = SHADOWS[preset];
  return { color: '000000', blur, distance, angle, transparency };
};

const advanced = (patch: CharAdvancedPatch): EditCommand => ({
  cmd: 'formatText',
  format: { kind: 'advanced', patch },
});

/** The commands that give the selected text a style of the gallery: its fill, then its effects. */
export function textLookCommands(l: Look): EditCommand[] {
  return [
    { cmd: 'formatText', format: { kind: 'color', hex: l.fill ?? 'FFFFFF' } },
    advanced({
      ...NO_EFFECTS,
      ...(l.line ? { textOutline: { color: l.line[0], width: l.line[1] } } : {}),
      ...(l.gradient ? { gradient: { from: l.gradient[0], to: l.gradient[1], angle: 90 } } : {}),
      ...(l.shadow ? { softShadow: shadowOf('offsetBottomRight') } : {}),
      ...(l.glow ? { glow: { color: l.glow, radius: 5, transparency: 40 } } : {}),
      ...(l.reflection ? { reflection: { size: 50, transparency: 50, distance: 0 } } : {}),
    }),
  ];
}

/** Home › Font › Text Effects and Typography. */
export function TextEffectsMenu({
  disabled,
  onPick,
}: {
  disabled: boolean;
  /** Runs the commands as one undo step. */
  onPick: (cmds: EditCommand[]) => void;
}) {
  const { t } = useTranslation();
  const label = t('textEffects.label');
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
        <Panel
          label={label}
          onPick={(cmds) => {
            close();
            onPick(cmds);
          }}
        />
      )}
    </Popover>
  );
}

function Panel({ label, onPick }: { label: string; onPick: (cmds: EditCommand[]) => void }) {
  const { t } = useTranslation();
  /** Outline › Weight keeps the colour picked last, and the other way round. */
  const [outline, setOutline] = useState({ color: '000000', width: 0.75 });
  const pick = (cmd: EditCommand) => onPick([cmd]);
  const letter = (style: CSSProperties): ReactNode => (
    <span aria-hidden="true" style={{ color: '#2f6db5', ...style }}>
      A
    </span>
  );
  const none = (kind: 'shadow' | 'reflection' | 'glow', patch: CharAdvancedPatch) => (
    <Choice
      cmd={advanced(patch)}
      label={t('pictureStyles.no', { effect: t(`docRibbon.shape.effect.${kind}`) })}
      data={`${kind}-none`}
      alone
      pick={pick}
    />
  );
  /** Typography: names one under the other. */
  const names = (part: string, entries: [string, string, CharAdvancedPatch][]) => (
    <div className={styles.menu} role="menu" aria-label={t(`textEffects.${part}`)}>
      {entries.map(([id, name, patch]) => (
        <Choice key={id} cmd={advanced(patch)} label={name} data={`${part}-${id}`} pick={pick} />
      ))}
    </div>
  );
  return (
    <div onKeyDown={gridKeys}>
      <Grid label={label} columns="repeat(5, 50px)">
        {TEXT_LOOKS.map((l) => (
          <button
            key={l.id}
            type="button"
            role="menuitem"
            className={shape.letter}
            data-choice={`look-${l.id}`}
            aria-label={t(`shapeFormatDoc.wordArt.${l.id}`)}
            title={t(`shapeFormatDoc.wordArt.${l.id}`)}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => onPick(textLookCommands(l))}
          >
            <span aria-hidden="true" style={wordArtLook(l)}>
              A
            </span>
          </button>
        ))}
      </Grid>
      <Parts
        label={label}
        closed
        parts={[
          {
            id: 'outline',
            label: t('textEffects.outline'),
            content: () => (
              <>
                <Palette
                  testId="text-effect-outline"
                  command={(color) =>
                    advanced({
                      textOutline: color === 'none' ? null : { color, width: outline.width },
                    })
                  }
                  pick={pick}
                />
                <Grid label={t('pictureStyles.weight')} columns="repeat(2, 96px)">
                  {BORDER_WEIGHTS.filter((w) => w <= 3).map((width) => (
                    <button
                      key={width}
                      type="button"
                      role="menuitemradio"
                      aria-checked={outline.width === width}
                      data-choice={`outline-weight-${width}`}
                      aria-label={t('shapeEffects.points', { n: width })}
                      title={t('shapeEffects.points', { n: width })}
                      onMouseDown={(e) => e.preventDefault()}
                      onClick={() => {
                        setOutline({ ...outline, width });
                        pick(advanced({ textOutline: { ...outline, width } }));
                      }}
                    >
                      <Sample weight={width} />
                    </button>
                  ))}
                </Grid>
              </>
            ),
          },
          {
            id: 'shadow',
            label: t('textEffects.shadow'),
            content: () => (
              <>
                {none('shadow', { softShadow: null, shadow: false })}
                <Grid label={t('textEffects.shadow')} columns="repeat(3, 54px)">
                  {TEXT_SHADOWS.map(([preset, css]) => (
                    <Choice
                      key={preset}
                      cmd={advanced({ softShadow: shadowOf(preset) })}
                      label={t(`shapeFormatDoc.textShadow.${preset}`)}
                      data={`shadow-${preset}`}
                      className={shape.letter}
                      pick={pick}
                    >
                      {letter({ textShadow: `${css} rgb(0 0 0 / 50%)` })}
                    </Choice>
                  ))}
                </Grid>
              </>
            ),
          },
          {
            id: 'reflection',
            label: t('textEffects.reflection'),
            content: () => (
              <>
                {none('reflection', { reflection: null })}
                <Grid label={t('textEffects.reflection')} columns="repeat(3, 54px)">
                  {TEXT_REFLECTIONS.map(([preset, share]) => (
                    <Choice
                      key={preset}
                      cmd={advanced({
                        reflection: { size: share * 100, transparency: 50, distance: 0 },
                      })}
                      label={t(`shapeFormatDoc.textReflection.${preset}`)}
                      data={`reflection-${preset}`}
                      className={shape.letter}
                      pick={pick}
                    >
                      {letter({
                        fontSize: 20,
                        WebkitBoxReflect: `below -5px linear-gradient(transparent ${100 - share * 80}%, rgb(0 0 0 / 50%))`,
                      })}
                    </Choice>
                  ))}
                </Grid>
              </>
            ),
          },
          {
            id: 'glow',
            label: t('textEffects.glow'),
            content: () => (
              <>
                {none('glow', { glow: null })}
                <Grid label={t('textEffects.glow')} columns="repeat(3, 54px)">
                  {TEXT_GLOWS.map(([radius, color]) => (
                    <Choice
                      key={color}
                      cmd={advanced({ glow: { color, radius, transparency: 40 } })}
                      label={`${t('shapeEffects.points', { n: radius })}, #${color}`}
                      data={`glow-${color}`}
                      className={shape.letter}
                      pick={pick}
                    >
                      {letter({
                        textShadow: `0 0 ${radius / 2}px #${color}, 0 0 ${radius}px #${color}`,
                      })}
                    </Choice>
                  ))}
                </Grid>
              </>
            ),
          },
          {
            id: 'numberStyles',
            label: t('textEffects.numberStyles'),
            content: () =>
              names('numberStyles', [
                ...(['default', 'lining', 'oldStyle'] as const).map(
                  (n): [string, string, CharAdvancedPatch] => [
                    n,
                    t(`textEffects.numForms.${n}`),
                    n === 'default' ? { numForm: n, numSpacing: n } : { numForm: n },
                  ],
                ),
                ...(['proportional', 'tabular'] as const).map(
                  (n): [string, string, CharAdvancedPatch] => [
                    n,
                    t(`textEffects.numForms.${n}`),
                    { numSpacing: n },
                  ],
                ),
              ]),
          },
          {
            id: 'ligatures',
            label: t('textEffects.ligatures'),
            content: () =>
              names(
                'ligatures',
                (['none', 'standard', 'all'] as const).map((l) => [
                  l,
                  t(`textEffects.ligatureKinds.${l}`),
                  { ligatures: l },
                ]),
              ),
          },
          {
            id: 'stylisticSets',
            label: t('textEffects.stylisticSets'),
            content: () =>
              names(
                'stylisticSets',
                [0, 1, 2, 3, 4, 5, 6, 7].map((n) => [
                  String(n),
                  n === 0 ? t('textEffects.none') : String(n),
                  { stylisticSet: n },
                ]),
              ),
          },
        ]}
      />
      <Choice
        cmd={advanced(NO_EFFECTS)}
        label={t('textEffects.clear')}
        data="clear-all"
        alone
        pick={pick}
      />
    </div>
  );
}
