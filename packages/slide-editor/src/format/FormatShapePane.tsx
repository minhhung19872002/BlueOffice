/**
 * Home › Drawing ⤡: the Format Shape pane. Shape options in three tabs (fill and line, effects,
 * size and properties), text options in two. Every change is one engine command.
 */
import { useTranslation } from '@blueoffice/i18n';
import type {
  SlideCommand,
  SlideEditResult,
  SlidePaintArrow,
  SlidePaintColor,
  SlidePaintEffect,
  SlidePaintFill,
  SlidePaintLine,
  SlidePaintPalette,
  SlidePaintStop,
  SlidePaintTextBox,
  SlidePaintTile,
  SlideShapeBox,
  SlideShapeFormat,
} from '@blueoffice/platform';
import { REFLECTION_PRESETS, ROTATION_PRESETS, SOFT_EDGE_PRESETS } from '@blueoffice/ui';
import {
  AlignVerticalJustifyCenter,
  ChevronDown,
  ChevronRight,
  Minus,
  Move,
  PaintBucket,
  Pentagon,
  Plus,
  Type,
} from 'lucide-react';
import { useEffect, useId, useRef, useState, type ReactNode } from 'react';
import {
  Check,
  Choice,
  ColorField,
  Gallery,
  NumberField,
  Radios,
  Tiles,
  cssOf,
  lengthUnit,
  roundTo,
} from './fields';
import styles from './format.module.css';

type Query = (cmd: SlideCommand) => Promise<SlideEditResult | null>;
type T = ReturnType<typeof useTranslation>['t'];

const scheme = (name: string, lumMod?: number, lumOff?: number): SlidePaintColor => ({
  rgb: '',
  scheme: name,
  ...(lumMod === undefined ? {} : { lumMod }),
  ...(lumOff === undefined ? {} : { lumOff }),
  transparency: 0,
});

/** `c` as the palette draws it (a colour made here has no `rgb` yet). */
function drawn(c: SlidePaintColor, palette: SlidePaintPalette | null): SlidePaintColor {
  if (c.rgb) return c;
  const same = palette?.theme
    .flatMap((x) => x.colors)
    .find((x) => x.scheme === c.scheme && x.lumMod === c.lumMod && x.lumOff === c.lumOff);
  return { ...c, rgb: same?.rgb ?? '808080' };
}

/** A section that folds away. */
function Section({
  id,
  title,
  open: first = false,
  children,
}: {
  id: string;
  title: string;
  open?: boolean;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(first);
  const body = useId();
  return (
    <section className={styles.section}>
      <button
        type="button"
        className={styles.fold}
        data-testid={`format-section-${id}`}
        aria-expanded={open}
        aria-controls={body}
        onClick={() => setOpen((o) => !o)}
      >
        {open ? <ChevronDown size={14} aria-hidden /> : <ChevronRight size={14} aria-hidden />}
        {title}
      </button>
      {open && (
        <div id={body} className={styles.body}>
          {children}
        </div>
      )}
    </section>
  );
}

// ------------------------------------------------------------------------ Fill

/** Background of a gradient for a thumbnail. */
function gradientCss(
  stops: SlidePaintStop[],
  path: string | undefined,
  angle: number,
  palette: SlidePaintPalette | null,
) {
  const list = [...stops]
    .sort((a, b) => a.pos - b.pos)
    .map((s) => `${cssOf(drawn(s.color, palette))} ${s.pos}%`)
    .join(', ');
  return path ? `radial-gradient(${list})` : `linear-gradient(${angle + 90}deg, ${list})`;
}

type Gradient = Extract<SlidePaintFill, { kind: 'gradient' }>;

const ACCENTS = [1, 2, 3, 4, 5, 6].map((n) => `accent${n}`);

/** Preset gradients: each accent light, from light to full, full to dark, and from the middle. */
const PRESET_GRADIENTS: { accent: string; row: number; fill: Gradient }[] = [
  {
    mods: [
      [20, 80],
      [60, 40],
    ] as const,
    path: undefined,
  },
  {
    mods: [
      [40, 60],
      [undefined, undefined],
    ] as const,
    path: undefined,
  },
  {
    mods: [
      [undefined, undefined],
      [50, undefined],
    ] as const,
    path: undefined,
  },
  {
    mods: [
      [20, 80],
      [undefined, undefined],
    ] as const,
    path: 'circle' as const,
  },
].flatMap(({ mods, path }, row) =>
  ACCENTS.map((accent) => ({
    accent,
    row,
    fill: {
      kind: 'gradient' as const,
      stops: mods.map(([mod, off], i) => ({ pos: i * 100, color: scheme(accent, mod, off) })),
      ...(path ? { path } : {}),
      angle: 90,
      rotate: true,
    },
  })),
);

const DIRECTIONS = [45, 90, 135, 0, 180, 315, 270, 225];

function GradientFields({
  id,
  t,
  fill,
  palette,
  set,
}: {
  id: string;
  t: T;
  fill: Gradient;
  palette: SlidePaintPalette | null;
  set: (f: Gradient) => void;
}) {
  const [at, setAt] = useState(0);
  const bar = useRef<HTMLDivElement>(null);
  const [drag, setDrag] = useState<{ i: number; pos: number } | null>(null);
  const i = Math.min(at, fill.stops.length - 1);
  const stop = fill.stops[i]!;
  /** Stops stay in order; the changed one stays chosen. */
  const put = (stops: SlidePaintStop[], chosen: SlidePaintStop) => {
    const sorted = [...stops].sort((a, b) => a.pos - b.pos);
    setAt(sorted.indexOf(chosen));
    set({ ...fill, stops: sorted });
  };
  const change = (n: number, patch: Partial<SlidePaintStop>) => {
    const next = { ...fill.stops[n]!, ...patch };
    put(
      fill.stops.map((s, k) => (k === n ? next : s)),
      next,
    );
  };
  const posAt = (x: number) => {
    const r = bar.current?.getBoundingClientRect();
    if (!r?.width) return 0;
    return Math.round(Math.min(1, Math.max(0, (x - r.left) / r.width)) * 100);
  };
  return (
    <>
      <Gallery
        id={`${id}-presets`}
        label={t('slideFormat.presetGradients')}
        face={
          <span
            className={styles.chipWide}
            style={{ background: gradientCss(fill.stops, fill.path, fill.angle, palette) }}
          />
        }
      >
        {(close) => (
          <Tiles
            columns={6}
            onPick={(f: Gradient) => {
              close();
              set(f);
            }}
            items={PRESET_GRADIENTS.map((p) => ({
              id: `${p.accent}-${p.row}`,
              label: t('slideFormat.gradientPreset', {
                name: t(`slideFormat.themeColor.${p.accent}`),
                n: p.row + 1,
              }),
              value: p.fill,
              face: (
                <span
                  className={styles.tileFill}
                  style={{ background: gradientCss(p.fill.stops, p.fill.path, 90, palette) }}
                />
              ),
            }))}
          />
        )}
      </Gallery>
      <Choice
        id={`${id}-type`}
        label={t('slideFormat.type')}
        value={fill.path ?? 'linear'}
        options={[
          ['linear', t('slideFormat.linear')],
          ['circle', t('slideFormat.radial')],
          ['rect', t('slideFormat.rectangular')],
          ['shape', t('slideFormat.path')],
        ]}
        onChange={(v) => {
          const rest = { ...fill };
          delete rest.path;
          set(v === 'linear' ? { ...rest, angle: fill.angle || 90 } : { ...rest, path: v });
        }}
      />
      {!fill.path && (
        <>
          <Gallery
            id={`${id}-direction`}
            label={t('slideFormat.direction')}
            face={
              <span
                className={styles.chipWide}
                style={{ background: gradientCss(fill.stops, undefined, fill.angle, palette) }}
              />
            }
          >
            {(close) => (
              <Tiles
                columns={4}
                onPick={(angle: number) => {
                  close();
                  set({ ...fill, angle });
                }}
                items={DIRECTIONS.map((a) => ({
                  id: String(a),
                  label: t('slideFormat.degrees', { n: a }),
                  value: a,
                  on: a === fill.angle,
                  face: (
                    <span
                      className={styles.tileFill}
                      style={{ background: gradientCss(fill.stops, undefined, a, palette) }}
                    />
                  ),
                }))}
              />
            )}
          </Gallery>
          <NumberField
            id={`${id}-angle`}
            label={t('slideFormat.angle')}
            value={roundTo(fill.angle, 1)}
            unit="°"
            min={0}
            max={359.9}
            step={10}
            onChange={(angle) => set({ ...fill, angle })}
          />
        </>
      )}
      <div className={styles.stopsHead}>{t('slideFormat.stops')}</div>
      <div className={styles.stops}>
        <div
          ref={bar}
          className={styles.bar}
          style={{ background: gradientCss(fill.stops, undefined, 0, palette) }}
        >
          {fill.stops.map((s, k) => (
            <button
              key={k}
              type="button"
              className={styles.stop}
              data-testid={`${id}-stop-${k}`}
              aria-pressed={k === i}
              aria-label={t('slideFormat.stopAt', { n: k + 1, pos: roundTo(s.pos) })}
              style={{
                left: `${drag?.i === k ? drag.pos : s.pos}%`,
                ['--stop' as string]: `#${drawn(s.color, palette).rgb}`,
              }}
              onClick={() => setAt(k)}
              onPointerDown={(e) => {
                e.currentTarget.setPointerCapture(e.pointerId);
                setAt(k);
              }}
              onPointerMove={(e) => {
                if (e.buttons & 1) setDrag({ i: k, pos: posAt(e.clientX) });
              }}
              onPointerUp={() => {
                if (drag?.i === k && drag.pos !== s.pos) change(k, { pos: drag.pos });
                setDrag(null);
              }}
              onPointerCancel={() => setDrag(null)}
              onKeyDown={(e) => {
                const by = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
                if (!by) return;
                e.preventDefault();
                change(k, { pos: Math.min(100, Math.max(0, Math.round(s.pos) + by)) });
              }}
            />
          ))}
        </div>
        <button
          type="button"
          className={styles.icon}
          data-testid={`${id}-stop-add`}
          aria-label={t('slideFormat.addStop')}
          title={t('slideFormat.addStop')}
          disabled={fill.stops.length >= 10}
          onClick={() => {
            const next = fill.stops[i + 1] ?? fill.stops[i - 1]!;
            const added = { ...stop, pos: Math.round((stop.pos + next.pos) / 2) };
            put([...fill.stops, added], added);
          }}
        >
          <Plus size={14} aria-hidden />
        </button>
        <button
          type="button"
          className={styles.icon}
          data-testid={`${id}-stop-remove`}
          aria-label={t('slideFormat.removeStop')}
          title={t('slideFormat.removeStop')}
          disabled={fill.stops.length <= 2}
          onClick={() => {
            setAt(Math.max(0, i - 1));
            set({ ...fill, stops: fill.stops.filter((_, k) => k !== i) });
          }}
        >
          <Minus size={14} aria-hidden />
        </button>
      </div>
      <ColorField
        id={`${id}-stop-color`}
        label={t('slideFormat.color')}
        value={drawn(stop.color, palette)}
        palette={palette}
        onChange={(color) => change(i, { color })}
      />
      <NumberField
        id={`${id}-stop-pos`}
        label={t('slideFormat.stopPosition')}
        value={roundTo(stop.pos)}
        unit="%"
        min={0}
        max={100}
        onChange={(pos) => change(i, { pos })}
      />
      <NumberField
        id={`${id}-stop-transparency`}
        label={t('slideFormat.transparency')}
        value={roundTo(stop.color.transparency, 1)}
        unit="%"
        min={0}
        max={100}
        slider={100}
        onChange={(transparency) => change(i, { color: { ...stop.color, transparency } })}
      />
      <Check
        id={`${id}-rotate`}
        label={t('slideFormat.rotateWithShape')}
        checked={fill.rotate}
        onChange={(rotate) => set({ ...fill, rotate })}
      />
    </>
  );
}

/** A preset pattern drawn from its pixels. */
function PatternFace({ tile, fg, bg }: { tile: number[]; fg: string; bg: string }) {
  const id = useId();
  return (
    <svg width="34" height="24" shapeRendering="crispEdges" aria-hidden="true">
      <pattern id={id} width="8" height="8" patternUnits="userSpaceOnUse">
        <rect width="8" height="8" fill={bg} />
        <path
          fill={fg}
          d={tile
            .flatMap((row, y) =>
              Array.from({ length: 8 }, (_, x) =>
                (row >> (7 - x)) & 1 ? `M${x} ${y}h1v1h-1z` : '',
              ),
            )
            .join('')}
        />
      </pattern>
      <rect width="34" height="24" fill={`url(#${id})`} />
    </svg>
  );
}

const TILE: SlidePaintTile = { tx: 0, ty: 0, sx: 100, sy: 100, algn: 'tl', flip: 'none' };
const ALIGNMENTS = ['tl', 't', 'tr', 'l', 'ctr', 'r', 'bl', 'b', 'br'] as const;

function PictureFields({
  id,
  t,
  fill,
  set,
  pick,
}: {
  id: string;
  t: T;
  fill: Extract<SlidePaintFill, { kind: 'picture' }>;
  set: (f: SlidePaintFill) => void;
  pick: () => void;
}) {
  const tile = fill.tile;
  const num = (
    k: 'tx' | 'ty' | 'sx' | 'sy',
    label: string,
    unit: string,
    min: number,
    max: number,
  ) =>
    tile && (
      <NumberField
        id={`${id}-${k}`}
        label={label}
        value={roundTo(tile[k])}
        unit={unit}
        min={min}
        max={max}
        onChange={(v) => set({ ...fill, tile: { ...tile, [k]: v } })}
      />
    );
  const edge = (i: 0 | 1 | 2 | 3, label: string) => (
    <NumberField
      id={`${id}-offset-${i}`}
      label={label}
      value={roundTo(fill.offsets[i])}
      unit="%"
      min={-1000}
      max={99}
      onChange={(v) => {
        const offsets = [...fill.offsets] as typeof fill.offsets;
        offsets[i] = v;
        set({ ...fill, offsets });
      }}
    />
  );
  return (
    <>
      <div className={styles.row}>
        <span>{t('slideFormat.pictureSource')}</span>
        <button type="button" data-testid={`${id}-insert`} onClick={pick}>
          {t('slideFormat.insertPicture')}
        </button>
      </div>
      <NumberField
        id={`${id}-transparency`}
        label={t('slideFormat.transparency')}
        value={roundTo(fill.transparency, 1)}
        unit="%"
        min={0}
        max={100}
        slider={100}
        onChange={(transparency) => set({ ...fill, transparency })}
      />
      <Check
        id={`${id}-tile`}
        label={t('slideFormat.tile')}
        checked={!!tile}
        onChange={(on) => {
          const rest = { ...fill };
          delete rest.tile;
          set(on ? { ...rest, tile: TILE } : rest);
        }}
      />
      {tile ? (
        <>
          {num('tx', t('slideFormat.offsetX'), 'pt', -4000, 4000)}
          {num('ty', t('slideFormat.offsetY'), 'pt', -4000, 4000)}
          {num('sx', t('slideFormat.scaleX'), '%', 1, 10000)}
          {num('sy', t('slideFormat.scaleY'), '%', 1, 10000)}
          <Choice
            id={`${id}-align`}
            label={t('slideFormat.tileAlign')}
            value={tile.algn}
            options={ALIGNMENTS.map((a) => [a, t(`slideFormat.align.${a}`)] as const)}
            onChange={(algn) => set({ ...fill, tile: { ...tile, algn } })}
          />
          <Choice
            id={`${id}-mirror`}
            label={t('slideFormat.mirror')}
            value={tile.flip}
            options={(['none', 'x', 'y', 'xy'] as const).map(
              (f) => [f, t(`slideFormat.mirrors.${f}`)] as const,
            )}
            onChange={(flip) => set({ ...fill, tile: { ...tile, flip } })}
          />
        </>
      ) : (
        <>
          {edge(0, t('slideFormat.offsetLeft'))}
          {edge(2, t('slideFormat.offsetRight'))}
          {edge(1, t('slideFormat.offsetTop'))}
          {edge(3, t('slideFormat.offsetBottom'))}
        </>
      )}
      <Check
        id={`${id}-rotate`}
        label={t('slideFormat.rotateWithShape')}
        checked={fill.rotate}
        onChange={(rotate) => set({ ...fill, rotate })}
      />
    </>
  );
}

/** What a fill of another kind starts from. */
function fillOfKind(kind: SlidePaintFill['kind'], from: SlidePaintFill): SlidePaintFill {
  const color =
    from.kind === 'solid'
      ? from.color
      : from.kind === 'gradient'
        ? from.stops[from.stops.length - 1]!.color
        : from.kind === 'pattern'
          ? from.fg
          : scheme('accent1');
  switch (kind) {
    case 'solid':
      return { kind, color };
    case 'gradient': {
      const base = color.scheme && !color.lumMod ? color.scheme : 'accent1';
      return {
        kind,
        stops: [
          { pos: 0, color: scheme(base, 20, 80) },
          { pos: 100, color: scheme(base) },
        ],
        angle: 90,
        rotate: true,
      };
    }
    case 'pattern':
      return { kind, preset: 'pct5', fg: { ...color, transparency: 0 }, bg: scheme('bg1') };
    default:
      return { kind: 'none' };
  }
}

function FillFields({
  id,
  t,
  fill,
  palette,
  set,
  pickPicture,
}: {
  id: string;
  t: T;
  fill: SlidePaintFill;
  palette: SlidePaintPalette | null;
  set: (f: SlidePaintFill) => void;
  /** Left out: text, which takes no picture. */
  pickPicture?: () => void;
}) {
  const pattern = fill.kind === 'pattern' ? fill : null;
  return (
    <>
      <Radios
        name={id}
        label={t('slideFormat.fillKind')}
        value={fill.kind === 'group' ? null : fill.kind}
        options={[
          ['none', t('slideFormat.noFill')],
          ['solid', t('slideFormat.solidFill')],
          ['gradient', t('slideFormat.gradientFill')],
          ...(pickPicture ? ([['picture', t('slideFormat.pictureFill')]] as const) : []),
          ['pattern', t('slideFormat.patternFill')],
        ]}
        onChange={(kind) => {
          if (kind === 'picture') pickPicture?.();
          else set(fillOfKind(kind, fill));
        }}
      />
      {fill.kind !== 'none' && fill.kind !== 'group' && <hr />}
      {fill.kind === 'solid' && (
        <SolidFields
          id={id}
          t={t}
          color={fill.color}
          palette={palette}
          set={(color) => set({ kind: 'solid', color })}
        />
      )}
      {fill.kind === 'gradient' && (
        <GradientFields id={id} t={t} fill={fill} palette={palette} set={set} />
      )}
      {fill.kind === 'picture' && pickPicture && (
        <PictureFields id={id} t={t} fill={fill} set={set} pick={pickPicture} />
      )}
      {pattern && (
        <>
          <div className={styles.stopsHead}>{t('slideFormat.pattern')}</div>
          <div data-testid={`${id}-patterns`}>
            <Tiles
              columns={6}
              onPick={(preset: string) => set({ ...pattern, preset })}
              items={(palette?.patterns ?? []).map((p, n) => ({
                id: p.preset,
                label: t('slideFormat.patternN', { n: n + 1 }),
                value: p.preset,
                on: p.preset === pattern.preset,
                face: (
                  <PatternFace
                    tile={p.tile}
                    fg={`#${drawn(pattern.fg, palette).rgb}`}
                    bg={`#${drawn(pattern.bg, palette).rgb}`}
                  />
                ),
              }))}
            />
          </div>
          <ColorField
            id={`${id}-fg`}
            label={t('slideFormat.foreground')}
            value={drawn(pattern.fg, palette)}
            palette={palette}
            onChange={(fg) => set({ ...pattern, fg })}
          />
          <ColorField
            id={`${id}-bg`}
            label={t('slideFormat.background')}
            value={drawn(pattern.bg, palette)}
            palette={palette}
            onChange={(bg) => set({ ...pattern, bg })}
          />
        </>
      )}
    </>
  );
}

function SolidFields({
  id,
  t,
  color,
  palette,
  set,
}: {
  id: string;
  t: T;
  color: SlidePaintColor;
  palette: SlidePaintPalette | null;
  set: (c: SlidePaintColor) => void;
}) {
  return (
    <>
      <ColorField
        id={`${id}-color`}
        label={t('slideFormat.color')}
        value={drawn(color, palette)}
        palette={palette}
        onChange={set}
      />
      <NumberField
        id={`${id}-transparency`}
        label={t('slideFormat.transparency')}
        value={roundTo(color.transparency, 1)}
        unit="%"
        min={0}
        max={100}
        slider={100}
        onChange={(transparency) => set({ ...color, transparency })}
      />
    </>
  );
}

// ------------------------------------------------------------------------ Line

const DASHES: readonly (readonly [string, string])[] = [
  ['solid', ''],
  ['sysDot', '2 2'],
  ['sysDash', '5 2'],
  ['dash', '7 5'],
  ['dashDot', '7 4 2 4'],
  ['lgDash', '12 5'],
  ['lgDashDot', '12 4 2 4'],
  ['lgDashDotDot', '12 3 2 3 2 3'],
];

const dashFace = (dash: string) => (
  <svg width="64" height="12" aria-hidden="true">
    <path d="M2 6h60" stroke="currentColor" strokeWidth="2" strokeDasharray={dash || undefined} />
  </svg>
);

const ARROWS = ['none', 'triangle', 'arrow', 'stealth', 'diamond', 'oval'] as const;
const ARROW_SIZES = (['sm', 'med', 'lg'] as const).flatMap((w) =>
  (['sm', 'med', 'lg'] as const).map((len) => `${w}-${len}` as const),
);

function LineFields({
  id,
  t,
  line,
  palette,
  text,
  set,
}: {
  id: string;
  t: T;
  line: SlidePaintLine;
  palette: SlidePaintPalette | null;
  /** Outline of text: no ends. */
  text?: boolean;
  set: (l: Partial<SlidePaintLine>) => void;
}) {
  const color = line.fill.kind === 'solid' ? line.fill.color : null;
  const end = (k: 'head' | 'tail') => {
    const a = line[k];
    return (
      <>
        <Choice
          id={`${id}-${k}`}
          label={t(`slideFormat.${k}`)}
          value={a.kind}
          options={ARROWS.map((v) => [v, t(`slideFormat.arrows.${v}`)] as const)}
          onChange={(kind) => set({ [k]: { ...a, kind } })}
        />
        <Choice
          id={`${id}-${k}-size`}
          label={t(`slideFormat.${k}Size`)}
          value={`${a.w}-${a.len}` as (typeof ARROW_SIZES)[number]}
          disabled={a.kind === 'none'}
          options={ARROW_SIZES.map(
            (v, n) => [v, t('slideFormat.arrowSize', { n: n + 1 })] as const,
          )}
          onChange={(v) => {
            const [w, len] = v.split('-') as [SlidePaintArrow['w'], SlidePaintArrow['len']];
            set({ [k]: { ...a, w, len } });
          }}
        />
      </>
    );
  };
  return (
    <>
      <Radios
        name={id}
        label={t('slideFormat.lineKind')}
        value={line.fill.kind === 'none' ? 'none' : line.fill.kind === 'solid' ? 'solid' : null}
        options={[
          ['none', t('slideFormat.noLine')],
          ['solid', t('slideFormat.solidLine')],
        ]}
        onChange={(kind) =>
          set({ fill: kind === 'none' ? { kind } : { kind, color: color ?? scheme('accent1') } })
        }
      />
      {color && (
        <>
          <hr />
          <SolidFields
            id={id}
            t={t}
            color={color}
            palette={palette}
            set={(c) => set({ fill: { kind: 'solid', color: c } })}
          />
          <NumberField
            id={`${id}-width`}
            label={t('slideFormat.width')}
            value={roundTo(line.width)}
            unit="pt"
            min={0}
            max={1584}
            step={0.25}
            onChange={(width) => set({ width })}
          />
          <Gallery
            id={`${id}-dash`}
            label={t('slideFormat.dash')}
            face={dashFace(DASHES.find(([d]) => d === line.dash)?.[1] ?? '')}
          >
            {(close) => (
              <Tiles
                columns={1}
                onPick={(dash: string) => {
                  close();
                  set({ dash });
                }}
                items={DASHES.map(([d, p]) => ({
                  id: d,
                  label: t(`slideFormat.dashes.${d}`),
                  value: d,
                  on: d === line.dash,
                  face: dashFace(p),
                }))}
              />
            )}
          </Gallery>
          <Choice
            id={`${id}-cap`}
            label={t('slideFormat.cap')}
            value={line.cap}
            options={(['sq', 'rnd', 'flat'] as const).map(
              (v) => [v, t(`slideFormat.caps.${v}`)] as const,
            )}
            onChange={(cap) => set({ cap })}
          />
          <Choice
            id={`${id}-join`}
            label={t('slideFormat.join')}
            value={line.join}
            options={(['round', 'bevel', 'miter'] as const).map(
              (v) => [v, t(`slideFormat.joins.${v}`)] as const,
            )}
            onChange={(join) => set({ join })}
          />
          {!text && end('head')}
          {!text && end('tail')}
        </>
      )}
    </>
  );
}

// --------------------------------------------------------------------- Effects

type Effect<K extends SlidePaintEffect['kind']> = Extract<SlidePaintEffect, { kind: K }>;

const SHADOW: Effect<'shadow'> = {
  kind: 'shadow',
  color: { rgb: '000000', transparency: 60 },
  size: 100,
  blur: 4,
  angle: 45,
  distance: 3,
};
/** Where the shadow falls: the eight directions around the shape, and behind it. */
const SHADOWS = [45, 90, 135, 0, null, 180, 315, 270, 225];

const REFLECTION: Effect<'reflection'> = {
  kind: 'reflection',
  transparency: 50,
  size: 35,
  blur: 0.5,
  distance: 0,
};

const GLOW_SIZES = [5, 8, 11, 18];

const box = (style: Record<string, string>) => <span className={styles.shape} style={style} />;

function EffectFields({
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
  const of = <K extends SlidePaintEffect['kind']>(kind: K) =>
    f.effects.find((e): e is Effect<K> => e.kind === kind) ?? null;
  const set = (effect: SlidePaintEffect) => run({ cmd: 'setShapeEffect', effect });
  const clear = (effect: SlidePaintEffect['kind']) => run({ cmd: 'clearShapeEffect', effect });
  const shadow = of('shadow');
  const reflection = of('reflection');
  const glow = of('glow');
  const soft = of('softEdge');
  const none = { id: 'none', label: t('slideFormat.noEffect'), value: null, face: box({}) };
  function presets<E extends SlidePaintEffect>(
    kind: E['kind'],
    columns: number,
    items: { id: string; label: string; value: E; face: ReactNode }[],
  ) {
    return (
      <Gallery id={`format-${kind}-presets`} label={t('slideFormat.presets')} face={box({})}>
        {(close) => (
          <Tiles
            columns={columns}
            items={[{ ...none, value: null as E | null }, ...items]}
            onPick={(e) => {
              close();
              if (e) set(e);
              else clear(kind);
            }}
          />
        )}
      </Gallery>
    );
  }
  /** A number of effect `e`; empty while the shape has none, and setting it adds the effect. */
  function num(
    e: SlidePaintEffect | null,
    base: SlidePaintEffect,
    key: string,
    label: string,
    unit: string,
    max: number,
    min = 0,
  ) {
    const read = (x: SlidePaintEffect) =>
      key === 'color'
        ? 'color' in x
          ? x.color.transparency
          : 0
        : Number((x as Partial<Record<string, unknown>>)[key]);
    return (
      <NumberField
        id={`format-${base.kind}-${key}`}
        label={label}
        value={e ? roundTo(read(e), 1) : null}
        unit={unit}
        min={min}
        max={max}
        slider={unit === '°' ? 359 : Math.min(max, 200)}
        onChange={(v) => {
          const x = e ?? base;
          if (key === 'color' && 'color' in x)
            set({ ...x, color: { ...x.color, transparency: v } });
          else set({ ...x, [key]: v });
        }}
      />
    );
  }
  const accent = (n: string) => drawn(scheme(n), palette);
  return (
    <>
      <Section id="shadow" title={t('slideFormat.shadow')}>
        {presets(
          'shadow',
          3,
          SHADOWS.map((a) => {
            const rad = ((a ?? 0) * Math.PI) / 180;
            const d = a === null ? 0 : 4;
            return {
              id: a === null ? 'center' : String(a),
              label:
                a === null ? t('slideFormat.shadowCenter') : t('slideFormat.shadowTo', { n: a }),
              value:
                a === null
                  ? { ...SHADOW, size: 102, blur: 5, distance: 0 }
                  : { ...SHADOW, angle: a },
              face: box({
                boxShadow: `${(d * Math.cos(rad)).toFixed(1)}px ${(d * Math.sin(rad)).toFixed(1)}px 4px 1px rgb(0 0 0 / 45%)`,
              }),
            };
          }),
        )}
        <ColorField
          id="format-shadow-rgb"
          label={t('slideFormat.color')}
          value={drawn((shadow ?? SHADOW).color, palette)}
          palette={palette}
          onChange={(color) => set({ ...(shadow ?? SHADOW), color })}
        />
        {num(shadow, SHADOW, 'color', t('slideFormat.transparency'), '%', 100)}
        {num(shadow, SHADOW, 'size', t('slideFormat.effectSize'), '%', 200, 1)}
        {num(shadow, SHADOW, 'blur', t('slideFormat.blur'), 'pt', 100)}
        {num(shadow, SHADOW, 'angle', t('slideFormat.angle'), '°', 359.9)}
        {num(shadow, SHADOW, 'distance', t('slideFormat.distance'), 'pt', 200)}
      </Section>
      <Section id="reflection" title={t('slideFormat.reflection')}>
        {presets(
          'reflection',
          3,
          REFLECTION_PRESETS.filter((p) => p.size !== null).map((p) => ({
            id: p.id,
            label: t(`shapeEffects.reflectionPreset.${p.id}`),
            value: { ...REFLECTION, size: (p.size ?? 0) * 100, distance: p.distance },
            face: (
              <span className={styles.mirror}>
                {box({})}
                <span
                  style={{
                    height: (p.size ?? 0) * 14,
                    marginTop: p.distance ? 3 : 0,
                  }}
                />
              </span>
            ),
          })),
        )}
        {num(reflection, REFLECTION, 'transparency', t('slideFormat.transparency'), '%', 100)}
        {num(reflection, REFLECTION, 'size', t('slideFormat.effectSize'), '%', 100)}
        {num(reflection, REFLECTION, 'blur', t('slideFormat.blur'), 'pt', 100)}
        {num(reflection, REFLECTION, 'distance', t('slideFormat.distance'), 'pt', 100)}
      </Section>
      <Section id="glow" title={t('slideFormat.glow')}>
        {presets(
          'glow',
          6,
          GLOW_SIZES.flatMap((size) =>
            ACCENTS.map((a) => ({
              id: `${a}-${size}`,
              label: t('slideFormat.glowOf', { n: size, name: t(`slideFormat.themeColor.${a}`) }),
              value: { kind: 'glow' as const, color: { ...scheme(a), transparency: 60 }, size },
              face: box({ boxShadow: `0 0 ${size / 2}px ${size / 4}px #${accent(a).rgb}` }),
            })),
          ),
        )}
        <ColorField
          id="format-glow-rgb"
          label={t('slideFormat.color')}
          value={drawn(glow?.color ?? scheme('accent1'), palette)}
          palette={palette}
          onChange={(color) => set({ kind: 'glow', size: glow?.size ?? 5, color })}
        />
        {num(
          glow,
          { kind: 'glow', color: { ...scheme('accent1'), transparency: 60 }, size: 5 },
          'size',
          t('slideFormat.effectSize'),
          'pt',
          150,
        )}
        {num(
          glow,
          { kind: 'glow', color: { ...scheme('accent1'), transparency: 60 }, size: 5 },
          'color',
          t('slideFormat.transparency'),
          '%',
          100,
        )}
      </Section>
      <Section id="softEdge" title={t('slideFormat.softEdges')}>
        {presets(
          'softEdge',
          3,
          SOFT_EDGE_PRESETS.filter((n) => n > 0).map((n) => ({
            id: String(n),
            label: t('slideFormat.points', { n }),
            value: { kind: 'softEdge' as const, size: n },
            face: box({ filter: `blur(${Math.min(4, 0.6 + n / 12)}px)` }),
          })),
        )}
        {num(soft, { kind: 'softEdge', size: 5 }, 'size', t('slideFormat.effectSize'), 'pt', 100)}
      </Section>
      {f.fillable && (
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
        </Section>
      )}
    </>
  );
}

// ------------------------------------------------------------ Size and text box

function SizeFields({
  t,
  b,
  slide,
  unit,
  run,
}: {
  t: T;
  b: SlideShapeBox;
  /** Width and height of the slide. */
  slide: readonly [number, number];
  unit: ReturnType<typeof lengthUnit>;
  run: (c: SlideCommand) => void;
}) {
  const [from, setFrom] = useState<{ x: 'corner' | 'center'; y: 'corner' | 'center' }>({
    x: 'corner',
    y: 'corner',
  });
  const set = (patch: Partial<SlideShapeBox>) =>
    run({ cmd: 'setShapeBox', box: { ...b, ...patch } });
  const length = (k: 'x' | 'y' | 'w' | 'h', label: string) => {
    const zero =
      k === 'x' && from.x === 'center'
        ? slide[0] / 2
        : k === 'y' && from.y === 'center'
          ? slide[1] / 2
          : 0;
    return (
      <NumberField
        id={`format-${k}`}
        label={label}
        value={roundTo((b[k] - zero) / unit.per)}
        unit={unit.label}
        min={k === 'x' || k === 'y' ? -300 : 0}
        max={300}
        step={unit.step}
        onChange={(v) => set({ [k]: v * unit.per + zero })}
      />
    );
  };
  const origin = (k: 'x' | 'y') => (
    <Choice
      id={`format-${k}-from`}
      label={t('slideFormat.from')}
      value={from[k]}
      options={[
        ['corner', t('slideFormat.topLeft')],
        ['center', t('slideFormat.center')],
      ]}
      onChange={(v) => setFrom((s) => ({ ...s, [k]: v }))}
    />
  );
  return (
    <>
      <Section id="size" title={t('slideFormat.size')} open>
        {length('h', t('slideFormat.h'))}
        {length('w', t('slideFormat.w'))}
        <NumberField
          id="format-rot"
          label={t('slideFormat.rot')}
          value={roundTo(b.rot, 1)}
          unit="°"
          min={-360}
          max={360}
          onChange={(rot) => set({ rot })}
        />
      </Section>
      <Section id="position" title={t('slideFormat.position')} open>
        {length('x', t('slideFormat.x'))}
        {origin('x')}
        {length('y', t('slideFormat.y'))}
        {origin('y')}
      </Section>
    </>
  );
}

const DIRECTION_KEYS = {
  horz: 'slideRibbon.direction.horz',
  vert: 'slideRibbon.direction.vert',
  vert270: 'slideRibbon.direction.vert270',
  wordArtVert: 'slideRibbon.direction.wordArtVert',
} as const;

function TextBoxFields({
  t,
  b,
  unit,
  run,
}: {
  t: T;
  b: SlidePaintTextBox;
  unit: ReturnType<typeof lengthUnit>;
  run: (c: SlideCommand) => void;
}) {
  const set = (to: Partial<SlidePaintTextBox>) => run({ cmd: 'setTextBox', to });
  const inset = (i: 0 | 1 | 2 | 3, label: string) => (
    <NumberField
      id={`format-inset-${i}`}
      label={label}
      value={roundTo(b.insets[i] / unit.per)}
      unit={unit.label}
      min={0}
      max={50}
      step={unit.step}
      onChange={(v) => {
        const insets = [...b.insets] as SlidePaintTextBox['insets'];
        insets[i] = v * unit.per;
        set({ insets });
      }}
    />
  );
  return (
    <>
      <Choice
        id="format-anchor"
        label={t('slideFormat.anchor')}
        value={b.anchor}
        options={[
          ['t', t('slideFormat.anchors.t')],
          ['ctr', t('slideFormat.anchors.ctr')],
          ['b', t('slideFormat.anchors.b')],
        ]}
        onChange={(anchor) => set({ anchor })}
      />
      <Choice
        id="format-vert"
        label={t('slideFormat.textDirection')}
        value={b.vert}
        options={[
          ...Object.entries(DIRECTION_KEYS).map(([v, key]) => [v, t(key)] as const),
          ...(b.vert in DIRECTION_KEYS ? [] : [[b.vert, t('slideFormat.other')] as const]),
        ]}
        onChange={(vert) => set({ vert })}
      />
      <Radios
        name="format-autofit"
        label={t('slideFormat.autofit')}
        value={b.autofit}
        options={[
          ['none', t('slideFormat.autofits.none')],
          ['shrink', t('slideFormat.autofits.shrink')],
          ['resize', t('slideFormat.autofits.resize')],
        ]}
        onChange={(autofit) => set({ autofit })}
      />
      {inset(0, t('slideFormat.insetLeft'))}
      {inset(2, t('slideFormat.insetRight'))}
      {inset(1, t('slideFormat.insetTop'))}
      {inset(3, t('slideFormat.insetBottom'))}
      <Check
        id="format-wrap"
        label={t('slideFormat.wrap')}
        checked={b.wrap}
        onChange={(wrap) => set({ wrap })}
      />
    </>
  );
}

// ------------------------------------------------------------------------ Pane

type Page = 'paint' | 'effects' | 'size' | 'textPaint' | 'textBox';

export function FormatShapePane({
  edit,
  query,
  run,
  pickPicture,
  slideSize = [960, 540],
}: {
  /** Asked again whenever the engine answers an edit. */
  edit: { selection: { length: number }; slide?: number; slidesChanged?: boolean } | null;
  query: Query;
  run: (cmd: SlideCommand) => void;
  /** A picture file as base64; `null` when none is chosen. */
  pickPicture: () => Promise<string | null>;
  /** Points. */
  slideSize?: readonly [number, number];
}) {
  const { t, i18n } = useTranslation();
  const unit = lengthUnit(i18n.language);
  const [f, setF] = useState<SlideShapeFormat | null>(null);
  const [palette, setPalette] = useState<SlidePaintPalette | null>(null);
  const [chosen, setPage] = useState<Page>('paint');
  const some = !!edit?.selection.length;
  useEffect(() => {
    let live = true;
    const ask = some
      ? query({ cmd: 'shapeFormat' }).then((r) => r?.shapeFormat ?? null)
      : Promise.resolve(null);
    void ask.then((x) => live && setF(x));
    return () => {
      live = false;
    };
  }, [query, edit, some]);
  // The colours follow the theme of the slide being edited.
  const theme = `${edit?.slide ?? ''}`;
  const changed = edit?.slidesChanged ? edit : null;
  useEffect(() => {
    let live = true;
    void query({ cmd: 'paintPalette' }).then((r) => {
      if (live && r?.paintPalette) setPalette(r.paintPalette);
    });
    return () => {
      live = false;
    };
  }, [query, theme, changed]);
  if (!f) return <p className={styles.hint}>{t('slideFormat.selectOne')}</p>;
  // Another object may have no text.
  const page = f.text || !chosen.startsWith('text') ? chosen : 'paint';
  const isText = page === 'textPaint' || page === 'textBox';
  const pages: { id: Page; label: string; icon: ReactNode }[] = isText
    ? [
        { id: 'textPaint', label: t('slideFormat.textPaint'), icon: <Type size={18} /> },
        {
          id: 'textBox',
          label: t('slideFormat.textBox'),
          icon: <AlignVerticalJustifyCenter size={18} />,
        },
      ]
    : [
        { id: 'paint', label: t('slideFormat.fillLine'), icon: <PaintBucket size={18} /> },
        { id: 'effects', label: t('slideFormat.effects'), icon: <Pentagon size={18} /> },
        { id: 'size', label: t('slideFormat.sizeProperties'), icon: <Move size={18} /> },
      ];
  const setFill = (fill: SlidePaintFill) => run({ cmd: 'setShapeFill', fill });
  const picture = () =>
    void pickPicture().then((data) => {
      if (!data) return;
      setFill(
        f.fill.kind === 'picture'
          ? { ...f.fill, data }
          : { kind: 'picture', data, offsets: [0, 0, 0, 0], transparency: 0, rotate: true },
      );
    });
  return (
    // Another object: its own fields, not the numbers typed for the last one.
    <div
      className={styles.pane}
      data-testid="format-shape"
      key={f.id}
      // Arrows, Enter and letters belong to the field here, not to the shape on the slide.
      onKeyDown={(e) => {
        const plain = !e.ctrlKey && !e.metaKey && !/^(F\d+|Escape)$/.test(e.key);
        if (plain || e.key.startsWith('Arrow')) e.stopPropagation();
      }}
    >
      <div role="tablist" aria-label={t('slideFormat.shape')} className={styles.kinds}>
        {([false, true] as const).map((text) => (
          <button
            key={String(text)}
            type="button"
            role="tab"
            data-testid={text ? 'format-text-options' : 'format-shape-options'}
            aria-selected={isText === text}
            disabled={text && !f.text}
            onClick={() => setPage(text ? 'textPaint' : 'paint')}
          >
            {t(text ? 'slideFormat.textOptions' : 'slideFormat.shapeOptions')}
          </button>
        ))}
      </div>
      <div role="tablist" aria-label={t('slideFormat.options')} className={styles.pages}>
        {pages.map((p) => (
          <button
            key={p.id}
            type="button"
            role="tab"
            data-testid={`format-page-${p.id}`}
            aria-selected={p.id === page}
            aria-label={p.label}
            title={p.label}
            onClick={() => setPage(p.id)}
          >
            {p.icon}
          </button>
        ))}
      </div>
      <div role="tabpanel" aria-label={pages.find((p) => p.id === page)?.label}>
        {page === 'paint' && (
          <>
            {f.fillable && (
              <Section id="fill" title={t('slideFormat.fill')} open>
                <FillFields
                  id="format-fill"
                  t={t}
                  fill={f.fill}
                  palette={palette}
                  set={setFill}
                  pickPicture={picture}
                />
              </Section>
            )}
            {f.lineable && (
              <Section id="line" title={t('slideFormat.line')} open={!f.fillable}>
                <LineFields
                  id="format-line"
                  t={t}
                  line={f.line}
                  palette={palette}
                  set={(line) => run({ cmd: 'setShapeLine', line })}
                />
              </Section>
            )}
            {!f.lineable && <p className={styles.hint}>{t('slideFormat.nothingHere')}</p>}
          </>
        )}
        {page === 'effects' &&
          (f.lineable ? (
            <EffectFields t={t} f={f} palette={palette} run={run} />
          ) : (
            <p className={styles.hint}>{t('slideFormat.nothingHere')}</p>
          ))}
        {page === 'size' && (
          <>
            {edit?.selection.length === 1 && (
              <SizeFields t={t} b={f.box} slide={slideSize} unit={unit} run={run} />
            )}
            {f.textBox && (
              <Section id="textBox" title={t('slideFormat.textBox')}>
                <TextBoxFields t={t} b={f.textBox} unit={unit} run={run} />
              </Section>
            )}
          </>
        )}
        {page === 'textPaint' && f.text && (
          <>
            <Section id="textFill" title={t('slideFormat.textFill')} open>
              <FillFields
                id="format-textFill"
                t={t}
                fill={f.text.fill}
                palette={palette}
                set={(fill) => run({ cmd: 'setTextPaint', fill })}
              />
            </Section>
            <Section id="textLine" title={t('slideFormat.textLine')}>
              <LineFields
                id="format-textLine"
                t={t}
                line={f.text.line}
                palette={palette}
                text
                set={(line) => run({ cmd: 'setTextPaint', line })}
              />
            </Section>
          </>
        )}
        {page === 'textBox' && f.textBox && (
          <Section id="textBox" title={t('slideFormat.textBox')} open>
            <TextBoxFields t={t} b={f.textBox} unit={unit} run={run} />
          </Section>
        )}
      </div>
    </div>
  );
}
