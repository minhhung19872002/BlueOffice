/** Ready-made effects as tiles: the galleries of the Format Shape pane and of the effect menus. */
import type { SlidePaintEffect, SlidePaintPalette } from '@blueoffice/platform';
import { REFLECTION_PRESETS, SOFT_EDGE_PRESETS } from '@blueoffice/ui';
import { drawn, scheme } from './fields';
import styles from './format.module.css';

type Label = (key: string, o?: Record<string, unknown>) => string;

export type Effect<K extends SlidePaintEffect['kind']> = Extract<SlidePaintEffect, { kind: K }>;

export const SHADOW: Effect<'shadow'> = {
  kind: 'shadow',
  color: { rgb: '000000', transparency: 60 },
  size: 100,
  blur: 4,
  angle: 45,
  distance: 3,
};
const INNER: Effect<'shadow'> = {
  ...SHADOW,
  inner: true,
  color: { rgb: '000000', transparency: 50 },
  blur: 5,
  distance: 4,
};
/** Where the shadow falls: the eight directions around the shape, and behind it. */
const SHADOWS = [45, 90, 135, 0, null, 180, 315, 270, 225];

/** Shadows on the ground: values measured on the reference app. */
const LEANING = (
  [
    ['upperLeft', 80, 6, 225, 0, 100, 23, 20, 'br', 'translate(-4px, 3px) skewX(35deg) scaleY(.4)'],
    [
      'upperRight',
      80,
      6,
      315,
      0,
      100,
      23,
      -20,
      'bl',
      'translate(4px, 3px) skewX(-35deg) scaleY(.4)',
    ],
    ['below', 85, 12, 90, 25, 90, -19, 0, 'b', 'translate(0, 11px) scaleY(.25)'],
    [
      'lowerLeft',
      80,
      6,
      135,
      1,
      100,
      -23,
      13.34,
      'br',
      'translate(-3px, 9px) skewX(-35deg) scaleY(.4)',
    ],
    [
      'lowerRight',
      80,
      6,
      45,
      1,
      100,
      -23,
      -13.34,
      'bl',
      'translate(3px, 9px) skewX(35deg) scaleY(.4)',
    ],
  ] as const
).map(([id, transparency, blur, angle, distance, size, height, skew, align, face]) => ({
  id,
  color: { rgb: '000000', transparency },
  blur,
  angle,
  distance,
  size,
  perspective: { height, skew, align },
  face,
}));

export const REFLECTION: Effect<'reflection'> = {
  kind: 'reflection',
  transparency: 50,
  size: 35,
  blur: 0.5,
  distance: 0,
};

/** Accent colours of a theme (ECMA-376 Part 1, §20.1.6.2 clrScheme). */
export const ACCENTS = [1, 2, 3, 4, 5, 6].map((n) => `accent${n}`);

const GLOW_SIZES = [5, 8, 11, 18];

export const box = (style: Record<string, string>) => (
  <span className={styles.shape} style={style} />
);

/** The outer shadows as tiles. */
export const shadowTiles = (t: Label) =>
  SHADOWS.map((a) => {
    const rad = ((a ?? 0) * Math.PI) / 180;
    const d = a === null ? 0 : 4;
    return {
      id: a === null ? 'center' : String(a),
      label: a === null ? t('slideFormat.shadowCenter') : t('slideFormat.shadowTo', { n: a }),
      value: a === null ? { ...SHADOW, size: 102, blur: 5, distance: 0 } : { ...SHADOW, angle: a },
      face: box({
        boxShadow: `${(d * Math.cos(rad)).toFixed(1)}px ${(d * Math.sin(rad)).toFixed(1)}px 4px 1px rgb(0 0 0 / 45%)`,
      }),
    };
  });

/** The inner shadows as tiles. */
export const innerTiles = (t: Label) =>
  SHADOWS.map((a) => {
    const rad = ((a ?? 0) * Math.PI) / 180;
    const d = a === null ? 0 : 3;
    return {
      id: a === null ? 'inner-center' : `inner-${a}`,
      label: a === null ? t('slideFormat.innerCenter') : t('slideFormat.innerTo', { n: a }),
      value: a === null ? { ...INNER, blur: 9, distance: 0 } : { ...INNER, angle: a },
      face: box({
        boxShadow: `inset ${(d * Math.cos(rad)).toFixed(1)}px ${(d * Math.sin(rad)).toFixed(1)}px 3px rgb(0 0 0 / 55%)`,
      }),
    };
  });

/** The shadows on the ground as tiles. */
export const leaningTiles = (t: Label) =>
  LEANING.map(({ id, face, ...p }) => ({
    id: `perspective-${id}`,
    label: t(`slideFormat.perspectiveTo.${id}`),
    value: { ...SHADOW, ...p },
    face: (
      <span className={styles.leaning}>
        <span style={{ transform: face }} />
        {box({})}
      </span>
    ),
  }));

/** The reflections as tiles. */
export const reflectionTiles = (t: Label) =>
  REFLECTION_PRESETS.filter((p) => p.size !== null).map((p) => ({
    id: p.id,
    label: t(`shapeEffects.reflectionPreset.${p.id}`),
    value: { ...REFLECTION, size: (p.size ?? 0) * 100, distance: p.distance },
    face: (
      <span className={styles.mirror}>
        {box({})}
        <span style={{ height: (p.size ?? 0) * 14, marginTop: p.distance ? 3 : 0 }} />
      </span>
    ),
  }));

/** Glows in the accent colours of the theme. */
export const glowTiles = (t: Label, palette: SlidePaintPalette | null) =>
  GLOW_SIZES.flatMap((size) =>
    ACCENTS.map((a) => ({
      id: `${a}-${size}`,
      label: t('slideFormat.glowOf', { n: size, name: t(`slideFormat.themeColor.${a}`) }),
      value: { kind: 'glow' as const, color: { ...scheme(a), transparency: 60 }, size },
      face: box({
        boxShadow: `0 0 ${size / 2}px ${size / 4}px #${drawn(scheme(a), palette).rgb}`,
      }),
    })),
  );

/** Soft edges as tiles. */
export const softTiles = (t: Label) =>
  SOFT_EDGE_PRESETS.filter((n) => n > 0).map((n) => ({
    id: String(n),
    label: t('slideFormat.points', { n }),
    value: { kind: 'softEdge' as const, size: n },
    face: box({ filter: `blur(${Math.min(4, 0.6 + n / 12)}px)` }),
  }));
