/**
 * The menus of Shape Fill, Shape Outline, Text Fill and Text Outline: the colours of the theme,
 * then none, any other colour, one picked from the screen, and pictures, gradients and textures of
 * a fill or the weight, dashes and arrows of a line.
 *
 * ECMA-376 Part 1, §20.1.8 fills, §20.1.2.2.24 ln.
 */
import type {
  SlideCommand,
  SlidePaintArrow,
  SlidePaintColor,
  SlidePaintFill,
  SlidePaintLine,
  SlidePaintPalette,
  SlidePaintStop,
} from '@blueoffice/platform';
import { Icon, requestMoreColors } from '@blueoffice/ui';
import { useEffect, useState, type ReactNode } from 'react';
import { Flyout, type FlyoutEntry } from './flyout';
import styles from './flyout.module.css';
import { DASHES, dashFace } from './format/dashes';
import {
  PICTURE,
  PRESET_GRADIENTS,
  TILE,
  TextureTiles,
  gradientCss,
} from './format/FormatShapePane';
import { ShapeColorMenu } from './format/ShapeColorMenu';
import { Tiles, plain } from './format/fields';
import format from './format/format.module.css';
import type { RibbonContext } from './ribbonTabs';

type Gradient = Extract<SlidePaintFill, { kind: 'gradient' }>;

/** Points of the Weight menu. */
const WEIGHTS = [0.25, 0.5, 0.75, 1, 1.5, 2.25, 3, 4.5, 6];

/** A colour lighter (`by` above 0) or darker, as a tint of the theme's colour where it is one. */
function shade(c: SlidePaintColor, by: number): SlidePaintColor {
  if (c.scheme && c.lumMod === undefined) {
    const mod = Math.round(100 - Math.abs(by) * 100);
    return { ...c, rgb: '', lumMod: mod, ...(by > 0 ? { lumOff: 100 - mod } : {}) };
  }
  const v = parseInt(c.rgb || '808080', 16);
  const to = by > 0 ? 255 : 0;
  const mix = [v >> 16, (v >> 8) & 255, v & 255].map((x) =>
    Math.round(x + (to - x) * Math.abs(by)),
  );
  const rgb = mix.map((x) => x.toString(16).padStart(2, '0')).join('');
  return { rgb: rgb.toUpperCase(), transparency: c.transparency };
}

/** Where the full colour lies, on a grid of three by three; the middle one is a circle. */
const WAYS = [225, 270, 315, 180, null, 0, 135, 90, 45] as const;

function variations(c: SlidePaintColor, by: number) {
  const stops: SlidePaintStop[] = [
    { pos: 0, color: shade(c, by) },
    { pos: 100, color: c },
  ];
  return WAYS.map((angle, i) => ({
    n: i + 1,
    fill: {
      kind: 'gradient',
      stops,
      ...(angle === null ? { path: 'circle' as const } : {}),
      angle: angle ?? 90,
      rotate: true,
    } satisfies Gradient,
  }));
}

function Gradients({
  c,
  of,
  onPick,
  more,
}: {
  c: RibbonContext;
  of: 'shape' | 'text' | 'cells';
  onPick: (f: SlidePaintFill) => void;
  more: () => void;
}) {
  const { t, palette: load, query } = c;
  const [palette, setPalette] = useState<SlidePaintPalette | null>(null);
  const [now, setNow] = useState<SlidePaintFill | null>(null);
  useEffect(() => {
    let live = true;
    void load?.().then((p) => live && setPalette(p));
    void query?.({ cmd: 'shapeFormat' }).then((r) => {
      const f = r?.shapeFormat;
      if (live && f) setNow(of === 'shape' ? f.fill : (f.text?.fill ?? null));
    });
    return () => {
      live = false;
    };
  }, [load, query, of]);
  const base: SlidePaintColor =
    now?.kind === 'solid'
      ? { ...now.color, transparency: 0 }
      : { rgb: '', scheme: 'accent1', transparency: 0 };
  const face = (f: Gradient) => (
    <span
      className={format.tileFill}
      style={{ background: gradientCss(f.stops, f.path, f.angle, palette) }}
    />
  );
  const set = (key: string, by: number) => (
    <>
      <div className={styles.heading}>{t(`slidePaint.${key}`)}</div>
      <Tiles
        columns={3}
        onPick={onPick}
        items={variations(base, by).map((v) => ({
          id: `${key}-${v.n}`,
          label: `${t(`slidePaint.${key}`)} ${v.n}`,
          value: v.fill,
          face: face(v.fill),
        }))}
      />
    </>
  );
  return (
    <div className={styles.fx}>
      <button type="button" data-tile="none" onClick={() => onPick({ kind: 'solid', color: base })}>
        {t('slidePaint.noGradient')}
      </button>
      {set('light', 0.6)}
      {set('dark', -0.5)}
      <div className={styles.heading}>{t('slideFormat.presetGradients')}</div>
      <Tiles
        columns={6}
        onPick={onPick}
        items={PRESET_GRADIENTS.map((p) => ({
          id: `${p.accent}-${p.row}`,
          label: t('slideFormat.gradientPreset', {
            name: t(`slideFormat.themeColor.${p.accent}`),
            n: p.row + 1,
          }),
          value: p.fill,
          face: face(p.fill),
        }))}
      />
      <button type="button" data-flyout-more="" onClick={more}>
        {t('slidePaint.moreGradients')}
      </button>
    </div>
  );
}

/** Rows of drawn lines with an entry for the page of the pane under them. */
function Lines<V>({
  rows,
  onPick,
  more,
}: {
  rows: readonly { id: string; label: string; caption?: string; value: V; face: ReactNode }[];
  onPick: (v: V) => void;
  more: { label: string; onSelect: () => void };
}) {
  return (
    <div className={styles.lines}>
      {rows.map((r) => (
        <button
          key={r.id}
          type="button"
          data-tile={r.id}
          aria-label={r.label}
          title={r.label}
          onClick={() => onPick(r.value)}
        >
          {r.caption && <span>{r.caption}</span>}
          {r.face}
        </button>
      ))}
      <button type="button" data-flyout-more="" onClick={more.onSelect}>
        {more.label}
      </button>
    </div>
  );
}

const end = (kind: SlidePaintArrow['kind']): SlidePaintArrow => ({ kind, w: 'med', len: 'med' });
type Ends = readonly [SlidePaintArrow['kind'], SlidePaintArrow['kind']];
const ENDS: readonly Ends[] = [
  ['none', 'none'],
  ['none', 'arrow'],
  ['arrow', 'none'],
  ['arrow', 'arrow'],
  ['none', 'triangle'],
  ['triangle', 'none'],
  ['triangle', 'triangle'],
  ['none', 'stealth'],
  ['stealth', 'stealth'],
  ['diamond', 'diamond'],
  ['oval', 'triangle'],
  ['oval', 'oval'],
];

/** Heads at the right end of a 96 × 14 strip; the left one is mirrored. */
const HEADS: Record<string, ReactNode> = {
  none: null,
  triangle: <path d="M94 7l-9-4.5v9z" />,
  arrow: <path d="M85 2.5L93 7l-8 4.5" fill="none" stroke="currentColor" strokeWidth="1.5" />,
  stealth: <path d="M94 7l-10-4.5 3 4.5-3 4.5z" />,
  diamond: <path d="M94 7l-5-4.5L84 7l5 4.5z" />,
  oval: <circle cx="89.5" cy="7" r="4" />,
};

const arrowFace = ([head, tail]: Ends) => (
  <svg width="96" height="14" aria-hidden="true" fill="currentColor">
    <path
      d={`M${head === 'none' ? 4 : 8} 7H${tail === 'none' ? 92 : 87}`}
      stroke="currentColor"
      strokeWidth="1.5"
    />
    {HEADS[tail]}
    <g transform="matrix(-1 0 0 1 96 0)">{HEADS[head]}</g>
  </svg>
);

export function PaintMenu({
  c,
  of,
  part,
  close,
}: {
  c: RibbonContext;
  of: 'shape' | 'text' | 'cells';
  part: 'fill' | 'line';
  close: () => void;
}) {
  const { t, run, exec } = c;
  const send = (cmd: SlideCommand) => {
    close();
    run(cmd);
  };
  const paint = (what: { fill?: SlidePaintFill; line?: Partial<SlidePaintLine> }) =>
    send(
      of === 'cells'
        ? { cmd: 'tableTextPaint', ...what }
        : of === 'text'
          ? { cmd: 'setTextPaint', ...what }
          : what.fill
            ? { cmd: 'setShapeFill', fill: what.fill }
            : { cmd: 'setShapeLine', line: what.line ?? {} },
    );
  const set = (f: SlidePaintFill) => paint(part === 'fill' ? { fill: f } : { line: { fill: f } });
  const color = (rgb: string) => set({ kind: 'solid', color: plain(rgb.toUpperCase()) });
  const pane = () => {
    close();
    exec(of === 'shape' ? 'format.objectPane' : 'format.textPane');
  };
  const svg = (content: ReactNode) => (
    <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      {content}
    </svg>
  );
  const bars = (d: string, width: number, dash?: string) => (
    <path d={d} stroke="currentColor" strokeWidth={width} strokeDasharray={dash} />
  );
  const { pickColor, pickPicture, query } = c;
  const entries: FlyoutEntry[] = [
    {
      id: 'more',
      label: t(part === 'fill' ? 'slidePaint.moreFill' : 'slidePaint.moreLine'),
      icon: <Icon name="slide.themeColors" size={16} />,
      onSelect: () => {
        close();
        requestMoreColors({ current: null, onPick: color });
      },
    },
    ...(pickColor
      ? [
          {
            id: 'eyedropper',
            label: t('slidePaint.eyedropper'),
            icon: svg(
              <>
                <path d="M2.5 13.5l1-3 5.5-5.5 2 2-5.5 5.5z" fill="#bcd7f5" stroke="#4a5568" />
                <path d="M8 4l4 4M10 6l2.5-2.5" stroke="#4a5568" strokeWidth="2.4" />
              </>,
            ),
            onSelect: () => {
              close();
              void pickColor().then((rgb) => rgb && color(rgb));
            },
          },
        ]
      : []),
    ...(part === 'fill'
      ? [
          {
            id: 'picture',
            label: t('slidePaint.picture'),
            icon: <Icon name="insert.image" size={16} />,
            enabled: !!pickPicture,
            onSelect: () => {
              close();
              void pickPicture?.().then((data) => data && set({ ...PICTURE, data }));
            },
          },
          {
            id: 'gradient',
            label: t('slidePaint.gradient'),
            icon: (
              <span
                className={styles.gradient}
                style={{ background: 'linear-gradient(135deg, #fff, #555)' }}
              />
            ),
            content: () => <Gradients c={c} of={of} onPick={set} more={pane} />,
          },
          {
            id: 'texture',
            label: t('slideFormat.texture'),
            icon: svg(
              <path
                d="M1.5 1.5h13v13h-13zM1.5 6h13M1.5 10h13M6 1.5V6M10 6v4M5 10v4.5M11 10v4.5"
                fill="#e8d3b0"
                stroke="#8a6a3c"
              />,
            ),
            enabled: !!query,
            content: () =>
              query && (
                <div className={styles.fx}>
                  <TextureTiles
                    t={t}
                    query={query}
                    onPick={(x) => set({ ...PICTURE, data: x.png, tile: TILE })}
                  />
                  <button type="button" data-flyout-more="" onClick={pane}>
                    {t('slidePaint.moreTextures')}
                  </button>
                </div>
              ),
          },
        ]
      : [
          {
            id: 'weight',
            label: t('slidePaint.weight'),
            icon: svg(
              <>
                {bars('M1 3h14', 1)}
                {bars('M1 7h14', 2)}
                {bars('M1 12h14', 3.5)}
              </>,
            ),
            content: () => (
              <Lines
                rows={WEIGHTS.map((w) => ({
                  id: `weight-${w}`,
                  label: t('slideFormat.points', { n: w.toLocaleString() }),
                  caption: t('slideFormat.points', { n: w.toLocaleString() }),
                  value: w,
                  face: (
                    <svg width="96" height="14" aria-hidden="true">
                      {bars('M2 7h92', (w * 4) / 3)}
                    </svg>
                  ),
                }))}
                onPick={(width) => paint({ line: { width } })}
                more={{ label: t('slidePaint.moreLines'), onSelect: pane }}
              />
            ),
          },
          {
            id: 'dashes',
            label: t('slidePaint.dashes'),
            icon: svg(
              <>
                {bars('M1 3h14', 1.5, '1.5 1.5')}
                {bars('M1 8h14', 1.5, '4 2')}
                {bars('M1 13h14', 1.5, '6 2 1.5 2')}
              </>,
            ),
            content: () => (
              <Lines
                rows={DASHES.map(([id, dash]) => ({
                  id,
                  label: t(`slideFormat.dashes.${id}`),
                  value: id,
                  face: dashFace(dash, 120),
                }))}
                onPick={(dash) => paint({ line: { dash } })}
                more={{ label: t('slidePaint.moreLines'), onSelect: pane }}
              />
            ),
          },
          ...(of === 'shape'
            ? [
                {
                  id: 'arrows',
                  label: t('slidePaint.arrows'),
                  icon: svg(
                    <path
                      d="M1 5h12M10 2l3 3-3 3M15 11H3M6 8l-3 3 3 3"
                      fill="none"
                      stroke="currentColor"
                    />,
                  ),
                  // Closed outlines have no ends (ECMA-376 Part 1, §20.1.8.38 headEnd).
                  enabled: !!c.state.openLine,
                  content: () => (
                    <Lines
                      rows={ENDS.map((e, i) => ({
                        id: `arrows-${i}`,
                        label: t('slidePaint.arrowEnds', {
                          head: t(`slideFormat.arrows.${e[0]}`),
                          tail: t(`slideFormat.arrows.${e[1]}`),
                        }),
                        value: e,
                        face: arrowFace(e),
                      }))}
                      onPick={([head, tail]) =>
                        paint({ line: { head: end(head), tail: end(tail) } })
                      }
                      more={{ label: t('slidePaint.moreArrows'), onSelect: pane }}
                    />
                  ),
                },
              ]
            : []),
        ]),
  ];
  return (
    <ShapeColorMenu
      load={c.palette ?? (() => Promise.resolve(null))}
      none={t(part === 'fill' ? 'slidePaint.noFill' : 'slidePaint.noLine')}
      onPick={(x) => set(x ? { kind: 'solid', color: x } : { kind: 'none' })}
      more={false}
    >
      <Flyout
        label={t(part === 'fill' ? 'slideFormat.fill' : 'slideFormat.line')}
        entries={entries}
      />
    </ShapeColorMenu>
  );
}
