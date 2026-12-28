import { useTranslation } from '@blueoffice/i18n';
import type { EditCommand, PatternFills } from '@blueoffice/platform';
import { useEffect, useId, useState, type CSSProperties, type ReactNode } from 'react';
import { ColorPalette, plainColor } from '../DocColorPalette';
import { BORDER_DASHES, BORDER_WEIGHTS } from '../PictureStyles';
import { usePreview } from './livePreview';
import {
  ARROWS,
  GRADIENTS,
  TEXT_GLOWS,
  TEXT_REFLECTIONS,
  TEXT_SHADOWS,
  TRANSPARENCIES,
  WORDART_LOOKS,
} from './looks';
import { gridKeys } from './gridKeys';
import styles from './shapeFormat.module.css';

/** Sends one choice of a menu and closes it. */
type Pick = (cmd: EditCommand) => void;

export function Choice({
  cmd,
  label,
  data,
  pick,
  className,
  alone,
  style,
  current,
  children,
}: {
  cmd: EditCommand;
  label: string;
  data: string;
  pick: Pick;
  className?: string;
  /** A button beside a grid, not one of its menu items. */
  alone?: boolean;
  style?: CSSProperties;
  /** It is what the object has. */
  current?: boolean;
  children?: ReactNode;
}) {
  const preview = usePreview();
  return (
    <button
      type="button"
      role={alone ? undefined : 'menuitem'}
      aria-current={current || undefined}
      className={alone ? styles.none : className}
      style={style}
      title={label}
      aria-label={label}
      data-choice={data}
      onMouseDown={(e) => e.preventDefault()}
      onClick={() => pick(cmd)}
      {...preview(cmd)}
    >
      {children ?? label}
    </button>
  );
}

export const Grid = ({
  label,
  columns,
  className = '',
  children,
}: {
  label: string;
  columns: string;
  className?: string;
  children: ReactNode;
}) => (
  <div
    className={`${styles.grid} ${className}`}
    style={{ gridTemplateColumns: columns }}
    role="menu"
    aria-label={label}
  >
    {children}
  </div>
);

/** A menu of parts: their names on the left, the shown one beside. */
export function Parts({
  label,
  parts,
  closed,
}: {
  label: string;
  parts: { id: string; label: string; content: () => ReactNode }[];
  /** No part is shown until one is chosen. */
  closed?: boolean;
}) {
  const [shown, setShown] = useState(closed ? undefined : parts[0]?.id);
  return (
    <div className={styles.parts} onKeyDown={gridKeys}>
      <div className={styles.kinds} role="group" aria-label={label}>
        {parts.map((p) => (
          <button
            key={p.id}
            type="button"
            aria-pressed={p.id === shown}
            data-part={p.id}
            onMouseDown={(e) => e.preventDefault()}
            onClick={() => setShown(p.id)}
          >
            {p.label}
          </button>
        ))}
      </div>
      <div>{parts.find((p) => p.id === shown)?.content()}</div>
    </div>
  );
}

export function Palette({
  testId,
  command,
  pick,
}: {
  testId: string;
  command: (color: string) => EditCommand;
  pick: Pick;
}) {
  const preview = usePreview();
  return (
    <ColorPalette
      kind="shading"
      value={null}
      testId={testId}
      onPick={(hex) => pick(command(hex ? plainColor(hex) : 'none'))}
      hover={(hex) => preview(command(hex ? plainColor(hex) : 'none'))}
    />
  );
}

const Transparencies = ({ of, pick }: { of: 'fill' | 'line'; pick: Pick }) => {
  const { t } = useTranslation();
  return (
    <Grid label={t('docRibbon.transparency')} columns="repeat(4, 58px)">
      {TRANSPARENCIES.map((n) => (
        <Choice
          key={n}
          cmd={{ cmd: 'shapeTransparency', [of]: n }}
          label={`${n}%`}
          data={`transparency:${n}`}
          pick={pick}
        />
      ))}
    </Grid>
  );
};

/** A sample of a pattern: `tile` has 8 rows of 8 pixels, bit 7 the left one. */
export function PatternSample({
  tile,
  fg,
  bg,
  width = 32,
  height = 24,
}: {
  tile: readonly number[];
  fg: string;
  bg: string;
  width?: number;
  height?: number;
}) {
  const id = useId();
  const pixels = tile.flatMap((row, y) =>
    Array.from({ length: 8 }, (_, x) => ((row >> (7 - x)) & 1 ? `M${x} ${y}h1v1h-1z` : '')),
  );
  return (
    <svg width={width} height={height} shapeRendering="crispEdges" aria-hidden="true">
      <pattern id={id} width="8" height="8" patternUnits="userSpaceOnUse">
        <rect width="8" height="8" fill={bg} />
        <path fill={fg} d={pixels.join('')} />
      </pattern>
      <rect width={width} height={height} fill={`url(#${id})`} />
    </svg>
  );
}

/** Shape Fill › Pattern: two colours and the preset patterns (§20.1.10.51). */
function PatternFill({
  color,
  pick,
  load,
}: {
  /** Foreground of a shape without a pattern (`RRGGBB`). */
  color: string;
  pick: Pick;
  load: () => Promise<PatternFills | null>;
}) {
  const { t } = useTranslation();
  const [all, setAll] = useState<PatternFills | null>(null);
  const [colors, setColors] = useState({ fg: color, bg: 'FFFFFF' });
  useEffect(() => {
    let live = true;
    void load().then((p) => {
      if (!live || !p) return;
      setAll(p);
      if (p.fill) setColors({ fg: p.fill.fg, bg: p.fill.bg });
    });
    return () => {
      live = false;
    };
    // Read when the part is opened.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const field = (which: 'fg' | 'bg', label: string) => (
    <label>
      {label}
      <input
        type="color"
        data-testid={`pattern-${which}`}
        value={`#${colors[which].toLowerCase()}`}
        onChange={(e) => setColors({ ...colors, [which]: e.target.value.slice(1).toUpperCase() })}
      />
    </label>
  );
  return (
    <>
      <div className={styles.patternColors}>
        {field('fg', t('shapeFormatDoc.foreground'))}
        {field('bg', t('shapeFormatDoc.background'))}
      </div>
      <Grid
        label={t('shapeFormatDoc.pattern')}
        columns="repeat(8, 38px)"
        className={styles.patterns}
      >
        {(all?.patterns ?? []).map(({ preset, tile }) => (
          <Choice
            key={preset}
            cmd={{ cmd: 'shapePattern', preset, ...colors }}
            label={
              preset.startsWith('pct')
                ? `${preset.slice(3)}%`
                : t(`shapeFormatDoc.patterns.${preset}`)
            }
            data={`pattern:${preset}`}
            current={preset === all?.fill?.preset}
            pick={pick}
          >
            <PatternSample tile={tile} fg={`#${colors.fg}`} bg={`#${colors.bg}`} />
          </Choice>
        ))}
      </Grid>
      {!all && <p className={styles.note}>{t('shapeEffects.loading')}</p>}
    </>
  );
}

/** Shape Fill ▾: colour, gradient, pattern, picture, transparency. */
export function ShapeFillPanel({
  color,
  pick,
  onPicture,
  loadPatterns,
}: {
  /** The current fill, which the gradients vary (`RRGGBB`). */
  color: string;
  pick: Pick;
  onPicture: () => void;
  loadPatterns: () => Promise<PatternFills | null>;
}) {
  const { t } = useTranslation();
  const tint = (dark: boolean) =>
    dark
      ? [`#${color}`, `color-mix(in srgb, #${color} 55%, #000)`]
      : [`color-mix(in srgb, #${color} 40%, #fff)`, `#${color}`];
  const gradients = (variation: 'light' | 'dark') => {
    const [a, b] = tint(variation === 'dark');
    return (
      <div key={variation} role="group" aria-label={t(`shapeFormatDoc.${variation}`)}>
        <p className={styles.heading}>{t(`shapeFormatDoc.${variation}`)}</p>
        <Grid label={t(`shapeFormatDoc.${variation}`)} columns="repeat(5, 44px)">
          {GRADIENTS.map(([name, css], index) => (
            <Choice
              key={name}
              cmd={{ cmd: 'shapeGradient', variation, index }}
              label={t(`shapeFormatDoc.toward.${name}`)}
              data={`gradient:${variation}:${index}`}
              pick={pick}
              style={{
                background: css
                  ? `linear-gradient(${css}, ${a}, ${b})`
                  : `radial-gradient(${a}, ${b})`,
              }}
            >
              {null}
            </Choice>
          ))}
        </Grid>
      </div>
    );
  };
  return (
    <Parts
      label={t('docRibbon.shape.fill')}
      parts={[
        {
          id: 'color',
          label: t('shapeFormatDoc.color'),
          content: () => (
            <Palette
              testId="shape-fill"
              command={(c) => ({ cmd: 'pictureShapeFill', color: c })}
              pick={pick}
            />
          ),
        },
        {
          id: 'gradient',
          label: t('shapeFormatDoc.gradient'),
          content: () => (
            <>
              <Choice
                cmd={{ cmd: 'shapeGradient', variation: 'none' }}
                label={t('shapeFormatDoc.noGradient')}
                data="gradient:none"
                alone
                pick={pick}
              />
              {gradients('light')}
              {gradients('dark')}
            </>
          ),
        },
        {
          id: 'pattern',
          label: t('shapeFormatDoc.pattern'),
          content: () => <PatternFill color={color} pick={pick} load={loadPatterns} />,
        },
        {
          id: 'transparency',
          label: t('docRibbon.transparency'),
          content: () => <Transparencies of="fill" pick={pick} />,
        },
        {
          id: 'picture',
          label: t('shapeFormatDoc.picture'),
          content: () => (
            <button
              type="button"
              className={styles.none}
              data-choice="fill-picture"
              onMouseDown={(e) => e.preventDefault()}
              onClick={onPicture}
            >
              {t('shapeFormatDoc.pictureFile')}
            </button>
          ),
        },
      ]}
    />
  );
}

/** A sample line: weight (points), dash pattern, arrow heads. */
export function Sample({
  weight = 1.5,
  dash,
  head,
  tail,
}: {
  weight?: number;
  dash?: string;
  head?: string;
  tail?: string;
}) {
  const mark = (kind: string | undefined, x: number, to: -1 | 1) => {
    if (!kind) return null;
    if (kind === 'oval') return <circle cx={x} cy="7" r="4" />;
    if (kind === 'diamond') return <path d={`M${x - 5} 7l5-5 5 5-5 5z`} />;
    const back = x - to * 9;
    if (kind === 'arrow')
      return (
        <path
          d={`M${back} 2L${x} 7L${back} 12`}
          fill="none"
          stroke="currentColor"
          strokeWidth="2"
        />
      );
    const notch = kind === 'stealth' ? `L${x - to * 6} 7` : '';
    return <path d={`M${back} 2L${x} 7L${back} 12${notch}z`} />;
  };
  return (
    <svg width="76" height="14" viewBox="0 0 76 14" fill="currentColor" aria-hidden="true">
      <path
        d="M6 7h64"
        stroke="currentColor"
        strokeWidth={Math.max(0.6, weight)}
        strokeDasharray={dash}
      />
      {mark(head, 5, -1)}
      {mark(tail, 71, 1)}
    </svg>
  );
}

/** Shape Outline ▾: colour, weight, dashes, arrows, transparency. */
export function ShapeOutlinePanel({ pick }: { pick: Pick }) {
  const { t } = useTranslation();
  return (
    <Parts
      label={t('docRibbon.shape.outline')}
      parts={[
        {
          id: 'color',
          label: t('shapeFormatDoc.color'),
          content: () => (
            <Palette
              testId="shape-outline"
              command={(color) => ({ cmd: 'pictureShapeOutline', color })}
              pick={pick}
            />
          ),
        },
        {
          id: 'weight',
          label: t('pictureStyles.weight'),
          content: () => (
            <Grid label={t('pictureStyles.weight')} columns="repeat(2, 96px)">
              {BORDER_WEIGHTS.map((weight) => (
                <Choice
                  key={weight}
                  cmd={{ cmd: 'pictureShapeOutline', weight }}
                  label={t('shapeEffects.points', { n: weight })}
                  data={`weight:${weight}`}
                  pick={pick}
                >
                  <Sample weight={weight} />
                </Choice>
              ))}
            </Grid>
          ),
        },
        {
          id: 'dashes',
          label: t('pictureStyles.dashes'),
          content: () => (
            <Grid label={t('pictureStyles.dashes')} columns="repeat(2, 96px)">
              {BORDER_DASHES.map(([dash, pattern]) => (
                <Choice
                  key={dash}
                  cmd={{ cmd: 'pictureShapeOutline', dash }}
                  label={t(`pictureStyles.dash.${dash}`)}
                  data={`dash:${dash}`}
                  pick={pick}
                >
                  <Sample weight={2} dash={pattern} />
                </Choice>
              ))}
            </Grid>
          ),
        },
        {
          id: 'arrows',
          label: t('shapeFormatDoc.arrows'),
          content: () => (
            <>
              <Grid label={t('shapeFormatDoc.arrows')} columns="repeat(2, 96px)">
                {ARROWS.map(([id, head, tail]) => (
                  <Choice
                    key={id}
                    cmd={{ cmd: 'shapeLineFormat', head, tail }}
                    label={t(`shapeFormatDoc.arrow.${id}`)}
                    data={`arrow:${id}`}
                    pick={pick}
                  >
                    <Sample head={head?.kind} tail={tail?.kind} />
                  </Choice>
                ))}
              </Grid>
              <p className={styles.note} style={{ padding: '0 6px 6px' }}>
                {t('shapeFormatDoc.arrowsNote')}
              </p>
            </>
          ),
        },
        {
          id: 'transparency',
          label: t('docRibbon.transparency'),
          content: () => <Transparencies of="line" pick={pick} />,
        },
      ]}
    />
  );
}

/** Look of an "A" in a WordArt style of the engine. */
export function wordArtLook(l: (typeof WORDART_LOOKS)[number]): CSSProperties {
  const shadows = [
    l.shadow ? '2px 2px 2px rgb(0 0 0 / 45%)' : '',
    l.glow ? `0 0 5px #${l.glow}, 0 0 8px #${l.glow}` : '',
  ].filter(Boolean);
  return {
    color: l.gradient || !l.fill ? 'transparent' : `#${l.fill}`,
    ...(l.gradient
      ? {
          backgroundImage: `linear-gradient(#${l.gradient[0]}, #${l.gradient[1]})`,
          backgroundClip: 'text',
          WebkitBackgroundClip: 'text',
        }
      : {}),
    WebkitTextStroke: l.line ? `1px #${l.line[0]}` : undefined,
    textShadow: shadows.join(', ') || undefined,
    WebkitBoxReflect: l.reflection
      ? 'below -7px linear-gradient(transparent 55%, rgb(0 0 0 / 40%))'
      : undefined,
  };
}

/** WordArt Styles › Quick Styles ▾. */
export function WordArtPanel({ pick }: { pick: Pick }) {
  const { t } = useTranslation();
  return (
    <Grid label={t('docRibbon.shape.wordArt')} columns="repeat(4, 50px)">
      {WORDART_LOOKS.map((l, index) => (
        <Choice
          key={l.id}
          cmd={{ cmd: 'wordArtStyle', index }}
          label={t(`shapeFormatDoc.wordArt.${l.id}`)}
          data={`wordart:${l.id}`}
          className={styles.letter}
          pick={pick}
        >
          <span aria-hidden="true" style={wordArtLook(l)}>
            A
          </span>
        </Choice>
      ))}
    </Grid>
  );
}

/** Text Fill ▾: colour, or a gradient of two colours. */
export function TextFillPanel({ pick }: { pick: Pick }) {
  const { t } = useTranslation();
  const pairs: [string, string, string][] = [
    ['sunrise', 'ED7D31', 'FFC000'],
    ['ocean', '1F4E9E', '3FB8C6'],
    ['meadow', '3F8F5B', 'C5D94E'],
    ['dusk', '5B3FA0', 'D58AC8'],
    ['steel', '404040', 'BFBFBF'],
  ];
  return (
    <Parts
      label={t('docRibbon.shape.textFill')}
      parts={[
        {
          id: 'color',
          label: t('shapeFormatDoc.color'),
          content: () => (
            <Palette
              testId="shape.textFill"
              command={(color) => ({ cmd: 'shapeTextFill', color })}
              pick={pick}
            />
          ),
        },
        {
          id: 'gradient',
          label: t('shapeFormatDoc.gradient'),
          content: () => (
            <Grid label={t('shapeFormatDoc.gradient')} columns="repeat(5, 44px)">
              {pairs.map(([name, from, to]) => (
                <Choice
                  key={name}
                  cmd={{ cmd: 'shapeTextFill', gradient: [from, to, 90] }}
                  label={t(`shapeEffects.gradient.${name}`)}
                  data={`text-gradient:${name}`}
                  pick={pick}
                  style={{ background: `linear-gradient(#${from}, #${to})` }}
                >
                  {null}
                </Choice>
              ))}
            </Grid>
          ),
        },
      ]}
    />
  );
}

/** Text Outline ▾: colour, weight. */
export function TextOutlinePanel({ pick }: { pick: Pick }) {
  const { t } = useTranslation();
  return (
    <Parts
      label={t('docRibbon.shape.textOutline')}
      parts={[
        {
          id: 'color',
          label: t('shapeFormatDoc.color'),
          content: () => (
            <Palette
              testId="shape.textOutline"
              command={(color) => ({ cmd: 'shapeTextOutline', color })}
              pick={pick}
            />
          ),
        },
        {
          id: 'weight',
          label: t('pictureStyles.weight'),
          content: () => (
            <Grid label={t('pictureStyles.weight')} columns="repeat(2, 96px)">
              {BORDER_WEIGHTS.filter((w) => w <= 3).map((weight) => (
                <Choice
                  key={weight}
                  cmd={{ cmd: 'shapeTextOutline', weight }}
                  label={t('shapeEffects.points', { n: weight })}
                  data={`text-weight:${weight}`}
                  pick={pick}
                >
                  <Sample weight={weight} />
                </Choice>
              ))}
            </Grid>
          ),
        },
      ]}
    />
  );
}

export type WarpPictures = { name: string; d: string }[];

/** Text Effects ▾: shadow, reflection, glow, Transform. */
export function TextEffectsPanel({
  pick,
  loadWarps,
}: {
  pick: Pick;
  loadWarps: () => Promise<WarpPictures>;
}) {
  const { t } = useTranslation();
  const [warps, setWarps] = useState<WarpPictures | null>(null);
  useEffect(() => {
    let live = true;
    loadWarps().then(
      (w) => live && setWarps(w),
      () => live && setWarps([]),
    );
    return () => {
      live = false;
    };
    // The drawings never change.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const letter = (style: CSSProperties) => (
    <span aria-hidden="true" style={{ color: '#2f6db5', ...style }}>
      A
    </span>
  );
  const none = (kind: 'shadow' | 'reflection' | 'glow') => (
    <Choice
      cmd={{ cmd: 'shapeTextEffect', kind, preset: 'none' }}
      label={t('pictureStyles.no', { effect: t(`docRibbon.shape.effect.${kind}`) })}
      data={`text-${kind}:none`}
      alone
      pick={pick}
    />
  );
  return (
    <Parts
      label={t('docRibbon.shape.textEffects')}
      parts={[
        {
          id: 'shadow',
          label: t('docRibbon.shape.effect.shadow'),
          content: () => (
            <>
              {none('shadow')}
              <Grid label={t('docRibbon.shape.effect.shadow')} columns="repeat(3, 54px)">
                {TEXT_SHADOWS.map(([preset, css]) => (
                  <Choice
                    key={preset}
                    cmd={{ cmd: 'shapeTextEffect', kind: 'shadow', preset }}
                    label={t(`shapeFormatDoc.textShadow.${preset}`)}
                    data={`text-shadow:${preset}`}
                    className={styles.letter}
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
          label: t('docRibbon.shape.effect.reflection'),
          content: () => (
            <>
              {none('reflection')}
              <Grid label={t('docRibbon.shape.effect.reflection')} columns="repeat(3, 54px)">
                {TEXT_REFLECTIONS.map(([preset, share]) => (
                  <Choice
                    key={preset}
                    cmd={{ cmd: 'shapeTextEffect', kind: 'reflection', preset }}
                    label={t(`shapeFormatDoc.textReflection.${preset}`)}
                    data={`text-reflection:${preset}`}
                    className={styles.letter}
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
          label: t('docRibbon.shape.effect.glow'),
          content: () => (
            <>
              {none('glow')}
              <Grid label={t('docRibbon.shape.effect.glow')} columns="repeat(3, 54px)">
                {TEXT_GLOWS.map(([n, c], i) => (
                  <Choice
                    key={c}
                    cmd={{ cmd: 'shapeTextEffect', kind: 'glow', preset: String(i) }}
                    label={`${t('shapeEffects.points', { n })}, #${c}`}
                    data={`text-glow:${i}`}
                    className={styles.letter}
                    pick={pick}
                  >
                    {letter({ textShadow: `0 0 ${n / 2}px #${c}, 0 0 ${n}px #${c}` })}
                  </Choice>
                ))}
              </Grid>
            </>
          ),
        },
        {
          id: 'transform',
          label: t('shapeFormatDoc.transform'),
          content: () => (
            <>
              <Choice
                cmd={{ cmd: 'shapeTextWarp', preset: 'none' }}
                label={t('shapeEffects.noWarp')}
                data="warp:none"
                alone
                pick={pick}
              />
              <Grid
                label={t('shapeFormatDoc.transform')}
                columns="repeat(5, 58px)"
                className={styles.warp}
              >
                {(warps ?? []).map((w) => (
                  <Choice
                    key={w.name}
                    cmd={{ cmd: 'shapeTextWarp', preset: w.name }}
                    label={t(`shapeEffects.warp.${w.name}`)}
                    data={`warp:${w.name}`}
                    pick={pick}
                  >
                    <svg viewBox="0 0 120 72" width="52" height="32" aria-hidden="true">
                      <path d={w.d} fill="currentColor" />
                    </svg>
                  </Choice>
                ))}
              </Grid>
              {!warps && <p className={styles.note}>{t('shapeEffects.loading')}</p>}
            </>
          ),
        },
      ]}
    />
  );
}
