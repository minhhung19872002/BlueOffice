/**
 * Format Shape › Effects › 3-D Format and 3-D Rotation (ECMA-376 Part 1, §20.1.5): bevels,
 * depth, contour, material, light and the angles of the camera.
 */
import type { useTranslation } from '@blueoffice/i18n';
import type {
  SlideCommand,
  SlidePaintPalette,
  SlideShapeFormat,
  SlideThreeD,
  SlideThreeDBevel,
} from '@blueoffice/platform';
import { ROTATION_PRESETS } from '@blueoffice/ui';
import { Choice, ColorField, Gallery, NumberField, Section, Tiles, drawn, roundTo } from './fields';
import styles from './format.module.css';

type T = ReturnType<typeof useTranslation>['t'];

export const BEVELS = [
  'none',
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
] as const;
const MATERIALS = [
  'matte',
  'warmMatte',
  'plastic',
  'metal',
  'softmetal',
  'dkEdge',
  'softEdge',
  'flat',
  'powder',
  'translucentPowder',
  'clear',
] as const;
const LIGHTS = [
  'threePt',
  'balanced',
  'soft',
  'harsh',
  'flood',
  'contrasting',
  'morning',
  'sunrise',
  'sunset',
  'chilly',
  'freezing',
  'flat',
  'twoPt',
  'glow',
  'brightRoom',
] as const;

/** How wide and how hard the edge of a bevel's thumbnail is. */
const EDGE: Record<string, readonly [width: number, soft: number]> = {
  circle: [3, 2],
  relaxedInset: [4, 3],
  cross: [2, 0],
  coolSlant: [3, 1],
  angle: [3, 0],
  softRound: [5, 4],
  convex: [4, 2],
  slope: [5, 1],
  divot: [2, 1],
  riblet: [2, 2],
  hardEdge: [1, 0],
  artDeco: [4, 0],
};

export function BevelFace({ preset }: { preset: string }) {
  const [w, soft] = EDGE[preset] ?? [0, 0];
  return (
    <span
      className={styles.shape}
      style={
        w
          ? {
              boxShadow: `inset ${w}px ${w}px ${soft}px rgb(255 255 255 / 75%), inset -${w}px -${w}px ${soft}px rgb(0 0 0 / 45%)`,
            }
          : undefined
      }
    />
  );
}

export function ThreeDFields({
  t,
  f,
  palette,
  run,
}: {
  t: T;
  f: SlideShapeFormat;
  palette: SlidePaintPalette | null;
  run: (c: SlideCommand) => void;
}) {
  const d = f.threeD;
  const set = (to: Partial<SlideThreeD>) => run({ cmd: 'setThreeD', to });
  const bevel = (key: 'top' | 'bottom') => {
    const b = d[key];
    const put = (patch: Partial<SlideThreeDBevel>) => {
      const next = { ...b, ...patch };
      if (next.preset === 'none' && patch.preset === undefined) next.preset = 'circle';
      set({ [key]: next });
    };
    const size = (k: 'width' | 'height') => (
      <NumberField
        id={`format-bevel-${key}-${k}`}
        label={t(`slideFormat.bevel.${k}`)}
        value={roundTo(b[k], 1)}
        unit="pt"
        min={0}
        max={1584}
        step={0.5}
        onChange={(v) => put({ [k]: v })}
      />
    );
    return (
      <>
        <Gallery
          id={`format-bevel-${key}`}
          label={t(`slideFormat.bevel.${key}`)}
          face={<BevelFace preset={b.preset} />}
        >
          {(close) => (
            <Tiles
              columns={4}
              items={BEVELS.map((p) => ({
                id: p,
                label: t(`slideFormat.bevel.preset.${p}`),
                value: p,
                face: <BevelFace preset={p} />,
                on: p === b.preset,
              }))}
              onPick={(preset) => {
                close();
                put({
                  preset,
                  width: b.width || 6,
                  height: b.height || 6,
                });
              }}
            />
          )}
        </Gallery>
        {size('width')}
        {size('height')}
      </>
    );
  };
  const edge = (key: 'depth' | 'contour') => {
    const e = d[key];
    return (
      <>
        <ColorField
          id={`format-${key}-rgb`}
          label={t(`slideFormat.${key}Color`)}
          value={e.color ? drawn(e.color, palette) : { rgb: '808080', transparency: 0 }}
          palette={palette}
          onChange={(color) => set({ [key]: { ...e, color } })}
        />
        <NumberField
          id={`format-${key}-size`}
          label={t(`slideFormat.${key}Size`)}
          value={roundTo(e.size, 1)}
          unit="pt"
          min={0}
          max={1584}
          step={0.5}
          slider={key === 'depth' ? 200 : 30}
          onChange={(size) => set({ [key]: { ...e, size } })}
        />
      </>
    );
  };
  const choice = (key: 'material' | 'light', names: readonly string[], value: string) => (
    <Choice
      id={`format-${key}`}
      label={t(`slideFormat.${key}`)}
      value={value}
      options={[
        ...names.map((n) => [n, t(`slideFormat.${key}s.${n}`)] as const),
        // One of the file that the list does not offer.
        ...(names.includes(value) ? [] : [[value, t('slideFormat.other')] as const]),
      ]}
      onChange={(v) => set({ [key]: v })}
    />
  );
  const turn = (key: 'x' | 'y' | 'z' | 'lightAngle', label: string) => (
    <NumberField
      id={`format-3d-${key}`}
      label={label}
      value={d[key]}
      unit="°"
      min={0}
      max={359.9}
      step={5}
      slider={359}
      onChange={(v) => set({ [key]: v })}
    />
  );
  return (
    <>
      <Section id="format3d" title={t('slideFormat.format3d')}>
        {bevel('top')}
        {bevel('bottom')}
        {edge('depth')}
        {edge('contour')}
        {choice('material', MATERIALS, d.material)}
        {choice('light', LIGHTS, d.light)}
        {turn('lightAngle', t('slideFormat.angle'))}
        <button
          type="button"
          data-testid="format-3d-reset"
          onClick={() => run({ cmd: 'resetThreeD' })}
        >
          {t('slideFormat.reset3d')}
        </button>
      </Section>
      <Section id="rotation3d" title={t('slideFormat.rotation3d')}>
        <Choice
          id="format-rotation3d"
          label={t('slideFormat.presets')}
          value={f.rotation3d ?? 'none'}
          options={[
            ...ROTATION_PRESETS.map((p) => [p, t(`shapeEffects.camera.${p}`)] as const),
            // A camera of the file that the gallery does not offer.
            ...(f.rotation3d && !ROTATION_PRESETS.includes(f.rotation3d)
              ? [[f.rotation3d, t('slideFormat.other')] as const]
              : []),
          ]}
          onChange={(p) =>
            run({
              cmd: 'shapeEffects',
              op: { kind: 'rotation3d', ...(p === 'none' ? {} : { preset: p }) },
            })
          }
        />
        {turn('x', t('slideFormat.turnX'))}
        {turn('y', t('slideFormat.turnY'))}
        {turn('z', t('slideFormat.turnZ'))}
        <NumberField
          id="format-3d-perspective"
          label={t('slideFormat.perspective')}
          value={d.perspective ?? 0}
          unit="°"
          min={0}
          max={120}
          step={5}
          slider={120}
          onChange={(perspective) => set({ perspective })}
        />
        <button
          type="button"
          data-testid="format-3d-reset-rotation"
          onClick={() => run({ cmd: 'resetThreeD', rotation: true })}
        >
          {t('slideFormat.reset3d')}
        </button>
      </Section>
    </>
  );
}
