/**
 * Shape Effects, Picture Effects and Text Effects: one entry for each kind of effect, its
 * ready-made ones beside it, and the page of the format pane with all of its numbers.
 *
 * ECMA-376 Part 1, §20.1.8.26 effectLst, §20.1.5.9 scene3d, §20.1.5.12 sp3d; for text those of
 * §21.1.2.3.9 rPr and §21.1.2.1.1 bodyPr.
 */
import type {
  SlideCommand,
  SlidePaintEffect,
  SlidePaintPalette,
  SlideThreeD,
} from '@blueoffice/platform';
import { ROTATION_PRESETS, rotationThumb, type WarpPreview } from '@blueoffice/ui';
import { Fragment, useEffect, useState, type CSSProperties, type ReactNode } from 'react';
import { Flyout, type FlyoutEntry } from './flyout';
import styles from './flyout.module.css';
import { Tiles } from './format/fields';
import format from './format/format.module.css';
import {
  SHADOW,
  glowTiles,
  innerTiles,
  leaningTiles,
  reflectionTiles,
  shadowTiles,
  softTiles,
} from './format/effectTiles';
import type { PaletteLoader } from './format/ShapeColorMenu';
import { BEVELS, BevelFace } from './format/ThreeDFields';
import type { RibbonContext } from './ribbonTabs';

type Kind = SlidePaintEffect['kind'];
type Tile<V> = { id: string; label: string; value: V; face: ReactNode };
type Look = Omit<Extract<SlideCommand, { cmd: 'setShapeLook' }>, 'cmd'>;

const bevel = (preset: string, width: number, height = width): Partial<SlideThreeD> => ({
  top: { preset, width, height },
});
const deep = (size: number) => ({ depth: { color: null, size } });
const glow = (n: number, size: number): SlidePaintEffect => ({
  kind: 'glow',
  color: { rgb: '', scheme: `accent${n}`, transparency: 60 },
  size,
});
const mirror: SlidePaintEffect = {
  kind: 'reflection',
  transparency: 55,
  size: 40,
  blur: 0.5,
  distance: 1,
};
const far: SlidePaintEffect = { ...SHADOW, blur: 8, distance: 6 };

/** Whole looks of BlueSlide's own, row by row: raised, solid, lit. */
const LOOKS: readonly Look[] = [
  { effects: [SHADOW], threeD: bevel('circle', 5, 2) },
  { effects: [far], threeD: { ...bevel('softRound', 10, 4), material: 'plastic' } },
  { effects: [mirror], threeD: bevel('relaxedInset', 6) },
  { effects: [SHADOW], threeD: { ...bevel('angle', 6, 4), material: 'metal' } },
  { effects: [], threeD: { ...bevel('circle', 3), ...deep(12) }, camera: 'obliqueTopRight' },
  { effects: [], threeD: { ...bevel('circle', 3), ...deep(18) }, camera: 'isometricRightUp' },
  { effects: [far], threeD: { ...bevel('angle', 4), ...deep(10) }, camera: 'perspectiveLeft' },
  { effects: [far], threeD: { ...bevel('angle', 4), ...deep(10) }, camera: 'perspectiveRight' },
  { effects: [glow(1, 8)], threeD: bevel('convex', 6) },
  { effects: [glow(2, 8)], threeD: { ...bevel('circle', 8, 5), material: 'plastic' } },
  { effects: [glow(6, 5), SHADOW], threeD: bevel('slope', 6, 3) },
  { effects: [mirror], threeD: { ...bevel('artDeco', 8, 4), material: 'metal' } },
];

function LookFace({ look, n }: { look: Look; n: number }) {
  const at = (look.effects ?? []).map((e) =>
    e.kind === 'glow' ? '0 0 6px 3px #6aa0e8' : e.kind === 'shadow' ? '3px 3px 5px #0007' : '',
  );
  const camera = look.camera;
  const style: CSSProperties = {
    display: 'inline-block',
    filter: at.some(Boolean)
      ? `drop-shadow(${at.find(Boolean)?.replace(/^(\S+ \S+ \S+) \S+(?= #)/, '$1')})`
      : undefined,
    transform:
      camera === 'obliqueTopRight'
        ? 'skewY(-8deg)'
        : camera === 'isometricRightUp'
          ? 'rotate(-24deg) skewX(-20deg)'
          : camera
            ? `perspective(60px) rotateY(${n % 2 ? -28 : 28}deg)`
            : undefined,
  };
  return (
    <span style={style}>
      <BevelFace preset={look.threeD?.top?.preset ?? 'none'} />
    </span>
  );
}

/** The letter that stands for text, with the effect of a tile of shapes. */
function onLetter<V>(tiles: Tile<V>[], style: (v: V) => CSSProperties): Tile<V>[] {
  return tiles.map((i) => ({
    ...i,
    face: (
      <span className={styles.letter} style={style(i.value)}>
        A
      </span>
    ),
  }));
}

function effectOnLetter(e: SlidePaintEffect): CSSProperties {
  if (e.kind === 'glow')
    return { textShadow: `0 0 ${e.size / 2 + 2}px #6aa0e8, 0 0 ${e.size / 2 + 2}px #6aa0e8` };
  if (e.kind !== 'shadow') return {};
  const a = (e.angle * Math.PI) / 180;
  const [x, y] = [Math.cos(a) * (e.distance ? 3 : 0), Math.sin(a) * (e.distance ? 3 : 0)];
  if (e.inner)
    return {
      color: '#d7dbe2',
      backgroundImage: `linear-gradient(${e.angle + 90}deg, #444, #fff 55%)`,
      backgroundClip: 'text',
      WebkitTextFillColor: 'transparent',
    };
  return { textShadow: `${x.toFixed(1)}px ${y.toFixed(1)}px 3px rgb(0 0 0 / 60%)` };
}

function Choices<V>({
  none,
  parts,
  columns,
  onPick,
  more,
}: {
  none?: Tile<V>;
  parts: { label: string; items: Tile<V>[]; columns?: number }[];
  columns: number;
  onPick: (v: V) => void;
  /** All numbers of the effect. */
  more?: { label: string; onSelect: () => void };
}) {
  const all = none ? [{ label: none.label, items: [none], columns }, ...parts] : parts;
  return (
    <div className={styles.fx}>
      {all.map((p) => (
        <Fragment key={p.label}>
          <div className={styles.heading}>{p.label}</div>
          <Tiles columns={p.columns ?? columns} items={p.items} onPick={onPick} />
        </Fragment>
      ))}
      {more && (
        <button type="button" data-flyout-more="" onClick={more.onSelect}>
          {more.label}
        </button>
      )}
    </div>
  );
}

function Glows({
  load,
  children,
}: {
  load: PaletteLoader;
  children: (p: SlidePaintPalette | null) => ReactNode;
}) {
  const [palette, setPalette] = useState<SlidePaintPalette | null>(null);
  useEffect(() => {
    let live = true;
    load().then(
      (p) => live && setPalette(p),
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [load]);
  return children(palette);
}

/** Text on a path, and text bent to a shape (§20.1.10.76 ST_TextShapeType). */
const ON_PATH = /^text(Arch|Circle|Button)(Up|Down)?$/;

function Warps({
  t,
  load,
  onPick,
}: {
  t: RibbonContext['t'];
  load: () => Promise<WarpPreview[] | null>;
  onPick: (preset: string | null) => void;
}) {
  const [list, setList] = useState<WarpPreview[] | null>(null);
  useEffect(() => {
    let live = true;
    load().then(
      (p) => live && setList(p ?? []),
      () => live && setList([]),
    );
    return () => {
      live = false;
    };
  }, [load]);
  const face = (content: ReactNode) => (
    <svg viewBox="0 0 120 72" width="50" height="30" aria-hidden="true" fill="currentColor">
      {content}
    </svg>
  );
  const tile = (p: WarpPreview): Tile<string | null> => ({
    id: p.name,
    label: t(`shapeEffects.warp.${p.name}`),
    value: p.name,
    face: face(<path d={p.d} />),
  });
  const path = (list ?? []).filter((p) => ON_PATH.test(p.name));
  const rest = (list ?? []).filter((p) => !ON_PATH.test(p.name));
  return (
    <Choices<string | null>
      columns={4}
      none={{
        id: 'none',
        label: t('shapeEffects.noWarp'),
        value: null,
        face: face(
          <text x="60" y="46" textAnchor="middle" fontSize="34">
            abcde
          </text>,
        ),
      }}
      parts={[
        { label: t('slideEffects.onPath'), items: path.map(tile) },
        {
          label: list ? t('slideEffects.bent') : t('shapeEffects.loading'),
          items: rest.map(tile),
        },
      ]}
      onPick={onPick}
    />
  );
}

export function EffectsMenu({
  c,
  of,
  close,
  loadWarps,
}: {
  c: Pick<RibbonContext, 't' | 'run' | 'exec' | 'palette'>;
  /**
   * What gets the effects. Text of cells has no solid and is not bent; a table has a shadow and a
   * reflection, its cells a bevel. A part of a chart is not turned and has no reflection.
   */
  of: 'chart' | 'shape' | 'picture' | 'text' | 'cells' | 'table';
  close: () => void;
  loadWarps?: () => Promise<WarpPreview[] | null>;
}) {
  const { t, run, exec } = c;
  const text = of === 'text' || of === 'cells';
  const send = (cmd: SlideCommand) => {
    close();
    run(cmd);
  };
  const pick = (kind: Kind) => (effect: SlidePaintEffect | null) => {
    if (of === 'table' && (kind === 'shadow' || kind === 'reflection'))
      return send(effect ? { cmd: 'tableEffect', effect } : { cmd: 'tableEffect', clear: kind });
    return send(
      effect
        ? { cmd: text ? 'setTextEffect' : 'setShapeEffect', effect }
        : { cmd: text ? 'clearTextEffect' : 'clearShapeEffect', effect: kind },
    );
  };
  const options = (label: string) =>
    of === 'chart'
      ? undefined
      : {
          label: t('slideEffects.options', { name: label }),
          onSelect: () => {
            close();
            exec(text ? 'format.textEffects' : 'format.shapeEffects');
          },
        };
  const plainFace = text ? (
    <span className={styles.letter}>A</span>
  ) : (
    <span className={format.shape} />
  );
  const face = (style: CSSProperties) =>
    text ? (
      <span className={styles.letter} style={style}>
        A
      </span>
    ) : (
      <span className={format.shape} style={{ ...style, margin: 0, width: 28, height: 26 }} />
    );
  const nothing = (label: string) => ({
    id: 'none',
    label,
    value: null as SlidePaintEffect | null,
    face: plainFace,
  });
  const dress = (tiles: Tile<SlidePaintEffect>[]): Tile<SlidePaintEffect | null>[] =>
    text ? onLetter(tiles, effectOnLetter) : tiles;
  const entry = (
    id: string,
    label: string,
    icon: ReactNode,
    content: () => ReactNode,
    enabled = true,
  ): FlyoutEntry => ({ id, label, icon, content, enabled });
  const names = {
    shadow: t('slideFormat.shadow'),
    reflection: t('slideFormat.reflection'),
    glow: t('slideFormat.glow'),
    soft: t('slideFormat.softEdges'),
    bevel: t(of === 'table' ? 'slideEffects.cellBevel' : 'slideEffects.bevel'),
    turn: t('slideFormat.rotation3d'),
  };
  const solid = of !== 'cells';
  const camera = (names: string[]): Tile<string | null>[] =>
    names.map((p) => ({
      id: p,
      label: t(`shapeEffects.camera.${p}`),
      value: p === 'none' ? null : p,
      face: rotationThumb(p),
    }));
  const cameras = (start: string) => ROTATION_PRESETS.filter((p) => p.startsWith(start));
  const entries: FlyoutEntry[] = [
    ...(text
      ? []
      : [
          entry(
            'preset',
            t('slideEffects.preset'),
            face({ boxShadow: 'inset -3px -3px 3px #0004, 2px 2px 3px #0005', borderRadius: 4 }),
            () => (
              <Choices<Look>
                columns={4}
                none={{ id: 'none', label: t('slideEffects.noPreset'), value: {}, face: plainFace }}
                parts={[
                  {
                    label: t('slideFormat.presets'),
                    items: LOOKS.map((look, i) => ({
                      id: `look-${i + 1}`,
                      label: t('slideEffects.look', { n: i + 1 }),
                      value: look,
                      face: <LookFace look={look} n={i} />,
                    })),
                  },
                ]}
                onPick={(look) => send({ cmd: 'setShapeLook', ...look })}
                more={options(t('slideFormat.format3d'))}
              />
            ),
          ),
        ]),
    entry(
      'shadow',
      names.shadow,
      face(text ? { textShadow: '2px 2px 2px #0008' } : { boxShadow: '2px 2px 3px #0008' }),
      () => (
        <Choices<SlidePaintEffect | null>
          columns={3}
          none={nothing(t('slideEffects.noShadow'))}
          parts={[
            { label: t('slideEffects.outer'), items: dress(shadowTiles(t)) },
            { label: t('slideFormat.innerShadows'), items: dress(innerTiles(t)) },
            { label: t('slideFormat.perspectiveShadows'), items: dress(leaningTiles(t)) },
          ]}
          onPick={pick('shadow')}
          more={of === 'table' ? undefined : options(names.shadow)}
        />
      ),
    ),
    entry(
      'reflection',
      names.reflection,
      <span className={format.mirror}>
        {face({ height: text ? undefined : 20 })}
        <span style={{ height: 8 }} />
      </span>,
      () => (
        <Choices<SlidePaintEffect | null>
          columns={3}
          none={nothing(t('shapeEffects.reflectionPreset.none'))}
          parts={[{ label: t('slideEffects.variations'), items: reflectionTiles(t) }]}
          onPick={pick('reflection')}
          more={of === 'table' ? undefined : options(names.reflection)}
        />
      ),
    ),
    entry(
      'glow',
      names.glow,
      face(text ? { textShadow: '0 0 4px #000a' } : { boxShadow: '0 0 4px 1px #0009' }),
      () => (
        <Glows load={c.palette ?? (() => Promise.resolve(null))}>
          {(palette) => (
            <Choices<SlidePaintEffect | null>
              columns={6}
              none={nothing(t('slideEffects.noGlow'))}
              parts={[{ label: t('slideEffects.variations'), items: glowTiles(t, palette) }]}
              onPick={pick('glow')}
              more={options(names.glow)}
            />
          )}
        </Glows>
      ),
    ),
    ...(text
      ? []
      : [
          entry('softEdges', names.soft, face({ filter: 'blur(1.5px)' }), () => (
            <Choices<SlidePaintEffect | null>
              columns={3}
              none={nothing(t('slideEffects.noSoftEdges'))}
              parts={[{ label: t('slideEffects.variations'), items: softTiles(t) }]}
              onPick={pick('softEdge')}
              more={options(names.soft)}
            />
          )),
        ]),
    entry(
      'bevel',
      names.bevel,
      face(
        text
          ? { textShadow: '-1px -1px 0 #fff, 1px 1px 1px #000c' }
          : { boxShadow: 'inset -3px -3px 3px #0005, inset 2px 2px 2px #fff', borderRadius: 4 },
      ),
      () => (
        <Choices<string>
          columns={4}
          none={{
            id: 'none',
            label: t('slideFormat.bevel.preset.none'),
            value: 'none',
            face: plainFace,
          }}
          parts={[
            {
              label: names.bevel,
              items: BEVELS.filter((p) => p !== 'none').map((p) => ({
                id: p,
                label: t(`slideFormat.bevel.preset.${p}`),
                value: p,
                face: <BevelFace preset={p} />,
              })),
            },
          ]}
          onPick={(preset) =>
            send(
              of === 'table'
                ? { cmd: 'tableCellBevel', ...(preset === 'none' ? {} : { preset }) }
                : {
                    cmd: text ? 'setTextThreeD' : 'setThreeD',
                    to: { top: { preset, width: 6, height: 6 } },
                  },
            )
          }
          more={of === 'table' ? undefined : options(t('slideFormat.format3d'))}
        />
      ),
      solid,
    ),
    entry(
      'rotation3d',
      names.turn,
      rotationThumb('isometricOffAxis1Left'),
      () => (
        <Choices<string | null>
          columns={4}
          none={camera(['none'])[0]}
          parts={[
            { label: t('slideEffects.parallel'), items: camera(cameras('isometric')) },
            { label: t('slideFormat.perspective'), items: camera(cameras('perspective')) },
            { label: t('slideEffects.oblique'), items: camera(cameras('oblique')) },
          ]}
          onPick={(p) =>
            send(
              text
                ? { cmd: 'setTextCamera', ...(p ? { preset: p } : {}) }
                : { cmd: 'shapeEffects', op: { kind: 'rotation3d', ...(p ? { preset: p } : {}) } },
            )
          }
          more={options(names.turn)}
        />
      ),
      solid,
    ),
    ...(text
      ? [
          entry(
            'transform',
            t('slideEffects.transform'),
            <span style={{ fontStyle: 'italic', transform: 'skewY(-8deg)' }}>abc</span>,
            () => (
              <Warps
                t={t}
                load={loadWarps ?? (() => Promise.resolve([]))}
                onPick={(p) =>
                  send({
                    cmd: 'shapeEffects',
                    op: { kind: 'textWarp', ...(p ? { preset: p } : {}) },
                  })
                }
              />
            ),
            solid,
          ),
        ]
      : []),
  ];
  const solidOf = (id: string) =>
    entries.filter((e) => typeof e === 'object' && 'id' in e && e.id === id);
  const shown =
    of === 'table'
      ? [...solidOf('bevel'), ...solidOf('shadow'), ...solidOf('reflection')]
      : of === 'chart'
        ? ['shadow', 'glow', 'softEdges', 'bevel'].flatMap(solidOf)
        : entries;
  return (
    <Flyout
      large
      entries={shown}
      label={t(
        of === 'picture'
          ? 'pictureStyles.effects'
          : text
            ? 'shapeEffects.textEffects'
            : 'slideRibbon.shapeEffects',
      )}
    />
  );
}
