import { useTranslation } from '@blueoffice/i18n';
import type { PictureCommand } from '@blueoffice/platform';
import { StyleStrip } from '@blueoffice/ui';
import { useState, type CSSProperties, type ReactNode } from 'react';
import { ColorPalette, plainColor } from './DocColorPalette';
import { usePreview } from './shapeFormat/livePreview';
import styles from './PictureStyles.module.css';

/**
 * Picture Format › Picture Styles: Quick Styles, Picture Border and Picture Effects. The
 * presets are the engine's (`bo_engine::doc_picstyle`); the thumbnails approximate them with
 * CSS on a small drawing of BlueOffice's own.
 */

type Send = (cmd: PictureCommand) => void;

/** Look of a quick style (mirrors `bo_engine::doc_picstyle::QUICK_STYLES`). */
export interface QuickLook {
  name: string;
  border?: [string, number];
  shadow?: 'down' | 'around' | 'inner';
  reflection?: boolean;
  soft?: number;
  bevel?: boolean;
  tilt?: 'left' | 'right' | 'back';
  shape?: 'ellipse' | 'round';
}

export const QUICK_LOOKS: QuickLook[] = [
  { name: 'whiteFrame', border: ['#fff', 3], shadow: 'down' },
  { name: 'thickBlack', border: ['#000', 3] },
  { name: 'shadow', shadow: 'around' },
  { name: 'softEdge', soft: 3 },
  { name: 'softOval', soft: 5, shape: 'ellipse' },
  { name: 'roundedReflection', shadow: 'down', reflection: true, shape: 'round' },
  { name: 'tiltedFrame', border: ['#fff', 2], shadow: 'down', tilt: 'back' },
  { name: 'reflection', reflection: true },
  { name: 'greyBevel', border: ['#bfbfbf', 2], bevel: true },
  { name: 'darkBevel', border: ['#404040', 2], shadow: 'down', bevel: true },
  { name: 'ovalFrame', border: ['#fff', 3], shadow: 'around', shape: 'ellipse' },
  { name: 'turnedLeft', shadow: 'down', tilt: 'left' },
  { name: 'turnedRight', shadow: 'down', tilt: 'right' },
  { name: 'roundedFrame', border: ['#fff', 2], reflection: true, tilt: 'back', shape: 'round' },
  { name: 'thinLine', border: ['#000', 1], shadow: 'inner' },
  { name: 'softRounded', soft: 2, bevel: true, shape: 'round' },
];

const TILT = {
  left: 'perspective(60px) rotateY(24deg)',
  right: 'perspective(60px) rotateY(-24deg)',
  back: 'perspective(60px) rotateX(18deg)',
};

/** A small picture (hills and a sun) with `style` on its frame. */
function Thumb({ style, reflection }: { style?: CSSProperties; reflection?: boolean }) {
  return (
    <span className={styles.thumb} aria-hidden="true">
      <span className={styles.frame} style={style}>
        <svg viewBox="0 0 36 26" preserveAspectRatio="none">
          <rect width="36" height="26" fill="#a9cdee" />
          <circle cx="27" cy="7" r="3.5" fill="#f2b33d" />
          <path d="M0 26 12 10l9 11 5-5 10 10z" fill="#3f8f5b" />
        </svg>
      </span>
      {reflection && <span className={styles.mirror} />}
    </span>
  );
}

function lookStyle(q: QuickLook): CSSProperties {
  const shadows = [
    q.shadow === 'down' ? '2px 2px 3px #0008' : '',
    q.shadow === 'around' ? '0 0 4px #000a' : '',
    q.shadow === 'inner' ? 'inset 0 0 4px #000a' : '',
    q.bevel ? 'inset 1px 1px 1px #fff, inset -1px -1px 1px #0007' : '',
  ].filter(Boolean);
  return {
    border: q.border ? `${q.border[1]}px solid ${q.border[0]}` : undefined,
    boxShadow: shadows.join(', ') || undefined,
    borderRadius: q.shape === 'ellipse' ? '50%' : q.shape === 'round' ? 5 : undefined,
    filter: q.soft ? `blur(${q.soft / 4}px)` : undefined,
    transform: q.tilt ? TILT[q.tilt] : undefined,
  };
}

function Tile({
  label,
  data,
  onPick,
  cmd,
  children,
}: {
  label: string;
  data: string;
  onPick: () => void;
  /** What it does, for the live preview. */
  cmd: PictureCommand;
  children: ReactNode;
}) {
  const preview = usePreview();
  return (
    <button
      type="button"
      role="menuitem"
      className={styles.tile}
      title={label}
      aria-label={label}
      data-picture-style={data}
      onMouseDown={(e) => e.preventDefault()}
      onClick={onPick}
      {...preview(cmd)}
    >
      {children}
    </button>
  );
}

/** The first quick styles on the ribbon itself, the arrow opening all of them. */
export function QuickStylesStrip({
  send,
  count = 5,
  disabled,
}: {
  send: Send;
  count?: number;
  disabled?: boolean;
}) {
  const { t } = useTranslation();
  return (
    <StyleStrip
      label={t('pictureStyles.quick')}
      choices={QUICK_LOOKS.map((q, i) => ({
        id: String(i),
        label: t(`pictureStyles.look.${q.name}`),
        preview: <Thumb style={lookStyle(q)} reflection={q.reflection} />,
      }))}
      count={count}
      disabled={disabled}
      onPick={(id) => send({ cmd: 'pictureQuickStyle', index: Number(id) })}
      testId="picture.quickStyles-menu"
    >
      {(close) => <QuickStylesPanel send={send} close={close} />}
    </StyleStrip>
  );
}

/** Content of Quick Styles ▾. */
export function QuickStylesPanel({ send, close }: { send: Send; close: () => void }) {
  const { t } = useTranslation();
  return (
    <div className={styles.grid} role="menu" aria-label={t('pictureStyles.quick')}>
      {QUICK_LOOKS.map((q, index) => (
        <Tile
          key={q.name}
          label={t(`pictureStyles.look.${q.name}`)}
          data={`quick:${index}`}
          cmd={{ cmd: 'pictureQuickStyle', index }}
          onPick={() => {
            close();
            send({ cmd: 'pictureQuickStyle', index });
          }}
        >
          <Thumb style={lookStyle(q)} reflection={q.reflection} />
        </Tile>
      ))}
    </div>
  );
}

/** Border weights (points). */
export const BORDER_WEIGHTS = [0.25, 0.5, 0.75, 1, 1.5, 2.25, 3, 4.5, 6];

/** Border dashes (§20.1.10.49 ST_PresetLineDashVal) with an SVG dash pattern. */
export const BORDER_DASHES: [string, string][] = [
  ['solid', ''],
  ['sysDot', '1.5 1.5'],
  ['sysDash', '4 2'],
  ['dash', '6 4'],
  ['dashDot', '6 3 1.5 3'],
  ['lgDash', '11 4'],
  ['lgDashDot', '11 3 1.5 3'],
];

/** Content of Picture Border ▾: colour, no outline, weight, dashes. */
export function PictureBorderPanel({
  send,
  close,
  colors,
}: {
  send: Send;
  close: () => void;
  /** The colours to choose from, of the file's theme (default: the document's). */
  colors?: ReactNode;
}) {
  const { t } = useTranslation();
  const preview = usePreview();
  const set = (v: { color?: string; weight?: number; dash?: string }) => {
    close();
    send({ cmd: 'pictureBorder', ...v });
  };
  return (
    <div>
      {colors ?? (
        <ColorPalette
          kind="shading"
          value={null}
          testId="picture-border"
          // "No fill" of the palette is the picture without a border.
          onPick={(hex) => set({ color: hex ? plainColor(hex) : 'none' })}
          hover={(hex) => preview({ cmd: 'pictureBorder', color: hex ? plainColor(hex) : 'none' })}
        />
      )}
      <div className={styles.heading}>{t('pictureStyles.weight')}</div>
      <div className={styles.rows} role="menu" aria-label={t('pictureStyles.weight')}>
        {BORDER_WEIGHTS.map((w) => (
          <button
            key={w}
            type="button"
            role="menuitem"
            data-border-weight={w}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => set({ weight: w })}
            {...preview({ cmd: 'pictureBorder', weight: w })}
          >
            <span>{t('shapeEffects.points', { n: w })}</span>
            <svg width="70" height="10" aria-hidden="true">
              <path d="M0 5h70" stroke="currentColor" strokeWidth={Math.max(0.6, w)} />
            </svg>
          </button>
        ))}
      </div>
      <div className={styles.heading}>{t('pictureStyles.dashes')}</div>
      <div className={styles.rows} role="menu" aria-label={t('pictureStyles.dashes')}>
        {BORDER_DASHES.map(([dash, pattern]) => (
          <button
            key={dash}
            type="button"
            role="menuitem"
            data-border-dash={dash}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => set({ dash })}
            {...preview({ cmd: 'pictureBorder', dash })}
          >
            <span>{t(`pictureStyles.dash.${dash}`)}</span>
            <svg width="70" height="10" aria-hidden="true">
              <path d="M0 5h70" stroke="currentColor" strokeWidth="2" strokeDasharray={pattern} />
            </svg>
          </button>
        ))}
      </div>
    </div>
  );
}

type Side =
  | 'topLeft'
  | 'top'
  | 'topRight'
  | 'left'
  | 'center'
  | 'right'
  | 'bottomLeft'
  | 'bottom'
  | 'bottomRight';
const SIDES: [Side, number, number][] = [
  ['bottomRight', 2, 2],
  ['bottom', 0, 2],
  ['bottomLeft', -2, 2],
  ['right', 2, 0],
  ['center', 0, 0],
  ['left', -2, 0],
  ['topRight', 2, -2],
  ['top', 0, -2],
  ['topLeft', -2, -2],
];
const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

const GLOW_COLORS = ['4472C4', 'ED7D31', 'A5A5A5', 'FFC000', '5B9BD5', '70AD47'];
const GLOW_SIZES = [5, 8, 11, 18];
const SOFT_EDGES = [1, 2.5, 5, 10, 25, 50];
const BEVELS = [
  'circle',
  'relaxedInset',
  'cross',
  'coolSlant',
  'angle',
  'softRound',
  'convex',
  'slope',
  'divot',
  'riblet',
  'hardEdge',
  'artDeco',
];
const REFLECTIONS = ['tight', 'half', 'full'].flatMap((size) =>
  ['Touching', '4', '8'].map((gap) => [size, gap] as const),
);
/** Rotations named in `shapeEffects.camera`, with a CSS likeness. */
const ROTATIONS: [string, string][] = [
  ['isometricLeftDown', 'rotateX(30deg) rotateY(35deg)'],
  ['isometricRightUp', 'rotateX(30deg) rotateY(-35deg)'],
  ['isometricTopUp', 'rotateX(50deg) rotateZ(-35deg)'],
  ['isometricBottomDown', 'rotateX(-50deg) rotateZ(35deg)'],
  ['isometricOffAxis1Left', 'rotateX(12deg) rotateY(45deg)'],
  ['isometricOffAxis1Right', 'rotateX(12deg) rotateY(-45deg)'],
  ['perspectiveFront', ''],
  ['perspectiveLeft', 'perspective(60px) rotateY(24deg)'],
  ['perspectiveRight', 'perspective(60px) rotateY(-24deg)'],
  ['perspectiveAbove', 'perspective(60px) rotateX(-24deg)'],
  ['perspectiveBelow', 'perspective(60px) rotateX(24deg)'],
  ['perspectiveRelaxed', 'perspective(50px) rotateX(45deg)'],
  ['obliqueTopLeft', 'skew(8deg, 8deg)'],
  ['obliqueTopRight', 'skew(-8deg, -8deg)'],
  ['obliqueBottomLeft', 'skew(-8deg, 8deg)'],
  ['obliqueBottomRight', 'skew(8deg, -8deg)'],
];

type Kind = Extract<PictureCommand, { cmd: 'pictureEffect' }>['kind'];
export const EFFECT_KINDS: Kind[] = [
  'preset',
  'shadow',
  'reflection',
  'glow',
  'softEdge',
  'bevel',
  'rotation',
];

/** The presets of one kind: engine name, label, thumbnail. */
export function effectPresets(
  kind: Kind,
  t: (key: string, o?: Record<string, unknown>) => string,
): { preset: string; label: string; style?: CSSProperties; reflection?: boolean }[] {
  switch (kind) {
    case 'preset':
      return Array.from({ length: 12 }, (_, i) => ({
        preset: String(i),
        label: t('pictureStyles.presetN', { n: i + 1 }),
        style: PRESET_STYLES[i],
        reflection: i === 5 || i === 9 || i === 11,
      }));
    case 'shadow':
      return [
        ...SIDES.map(([side, x, y]) => ({
          preset: `outer${cap(side)}`,
          label: t('pictureStyles.outer', { side: t(`pictureStyles.side.${side}`) }),
          style: { boxShadow: `${x}px ${y}px 3px #0009` },
        })),
        ...SIDES.map(([side, x, y]) => ({
          preset: `inner${cap(side)}`,
          label: t('pictureStyles.inner', { side: t(`pictureStyles.side.${side}`) }),
          style: { boxShadow: `inset ${-x}px ${-y}px 3px #000a` },
        })),
      ];
    case 'reflection':
      return REFLECTIONS.map(([size, gap]) => ({
        preset: `${size}${gap}`,
        label: `${t(`pictureStyles.reflect.${size}`)}, ${
          gap === 'Touching' ? t('pictureStyles.touching') : t('pictureStyles.gap', { n: gap })
        }`,
        reflection: true,
      }));
    case 'glow':
      return GLOW_SIZES.flatMap((n) =>
        GLOW_COLORS.map((c) => ({
          preset: `${n}:${c}`,
          label: `${t('shapeEffects.points', { n })}, #${c}`,
          style: { boxShadow: `0 0 ${n / 2}px ${n / 5}px #${c}` },
        })),
      );
    case 'softEdge':
      return SOFT_EDGES.map((n) => ({
        preset: String(n),
        label: t('shapeEffects.points', { n }),
        style: { filter: `blur(${Math.min(2.5, n / 6)}px)` },
      }));
    case 'bevel':
      return BEVELS.map((name, i) => ({
        preset: name,
        label: t(`pictureStyles.bevel.${name}`),
        style: {
          boxShadow: `inset ${1 + (i % 3)}px ${1 + (i % 3)}px ${i % 4}px #fffc, inset -${1 + (i % 3)}px -${1 + (i % 3)}px ${i % 4}px #0008`,
        },
      }));
    case 'rotation':
      return ROTATIONS.map(([name, transform]) => ({
        preset: name,
        label: t(`shapeEffects.camera.${name}`),
        style: { transform: transform || undefined },
      }));
  }
}

const RAISED = 'inset 1px 1px 1px #fff, inset -1px -1px 1px #0008';
const PRESET_STYLES: CSSProperties[] = [
  { boxShadow: '2px 2px 3px #0009' },
  { boxShadow: `0 2px 3px #0009, ${RAISED}` },
  { boxShadow: RAISED },
  { boxShadow: 'inset 2px 2px 2px #fffc, inset -2px -2px 2px #0008' },
  { boxShadow: `0 0 4px #0009, ${RAISED}` },
  {},
  { boxShadow: '0 0 3px 1px #4472c4' },
  { filter: 'blur(1px)' },
  { boxShadow: `2px 2px 3px #0009, ${RAISED}`, transform: 'perspective(60px) rotateX(18deg)' },
  { boxShadow: RAISED },
  { boxShadow: 'inset 0 0 4px #000a' },
  { boxShadow: '2px 2px 3px #0009', transform: 'rotateX(12deg) rotateY(-35deg)' },
];

/** Content of Picture Effects ▾: the kinds on the left, the presets of the shown one beside. */
export function PictureEffectsPanel({ send, close }: { send: Send; close: () => void }) {
  const { t } = useTranslation();
  const [kind, setKind] = useState<Kind>('preset');
  const pick = (preset: string) => {
    close();
    send({ cmd: 'pictureEffect', kind, preset });
  };
  return (
    <div className={styles.effects}>
      <div className={styles.kinds} role="group" aria-label={t('pictureStyles.effects')}>
        {EFFECT_KINDS.map((k) => (
          <button
            key={k}
            type="button"
            aria-pressed={k === kind}
            data-effect-kind={k}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => setKind(k)}
          >
            {t(`pictureStyles.kind.${k}`)}
          </button>
        ))}
      </div>
      <div>
        <button
          type="button"
          className={styles.none}
          data-picture-style="none"
          onMouseDown={(e) => e.preventDefault()}
          onClick={() => pick('none')}
        >
          {t('pictureStyles.no', { effect: t(`pictureStyles.kind.${kind}`) })}
        </button>
        <div className={styles.grid} role="menu" aria-label={t(`pictureStyles.kind.${kind}`)}>
          {effectPresets(kind, (k, o) => t(k, o)).map((p) => (
            <Tile
              key={p.preset}
              label={p.label}
              data={`${kind}:${p.preset}`}
              cmd={{ cmd: 'pictureEffect', kind, preset: p.preset }}
              onPick={() => pick(p.preset)}
            >
              <Thumb style={p.style} reflection={p.reflection} />
            </Tile>
          ))}
        </div>
      </div>
    </div>
  );
}
