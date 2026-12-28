/**
 * Format tab of a chart: Shape Styles and WordArt Styles act on the chart element picked in
 * Current Selection, through the element options of `setChart` (one undo step each).
 */
import type {
  ChartElementsInfo,
  ChartElementsPatch,
  ChartLookPatch,
  SlideCommand,
  SlidePaintColor,
} from '@blueoffice/platform';
import { Icon, StyleStrip, type RibbonGroup, type RibbonItem } from '@blueoffice/ui';
import { useEffect, useState } from 'react';
import { DASHES } from './format/fields';
import { ShapeColorMenu, type PaletteLoader } from './format/ShapeColorMenu';
import { EffectsMenu } from './fxMenus';
import styles from './ribbonTabs.module.css';

/** A colour as the chart options take it: a theme colour stays one, with its lighter variant. */
export function chartColor(c: SlidePaintColor): string {
  if (!c.scheme) return `#${c.rgb}`;
  if (c.lumMod === undefined && c.lumOff === undefined) return c.scheme;
  return `${c.scheme}/${c.lumMod ?? 100}/${c.lumOff ?? 0}`;
}

/** The change that gives `element` a fill; `null` = it has none. */
export function chartFillPatch(element: string, fill: string | null): ChartElementsPatch | null {
  if (element === 'chartArea') return { chartArea: { fill } };
  if (element === 'plotArea') return { plotArea: { fill } };
  if (element.startsWith('series.')) return { series: [{ index: Number(element.slice(7)), fill }] };
  return null;
}

/** The change that gives `element` a line; `null` = it has none. */
export function chartLinePatch(element: string, line: string | null): ChartElementsPatch | null {
  if (element === 'chartArea') return { chartArea: { line } };
  if (element === 'gridlines') return { gridlines: { color: line } };
  if (element.startsWith('series.')) return { series: [{ index: Number(element.slice(7)), line }] };
  return null;
}

/** The change `look` to `element`; `null` = it has no line, effects and bevel of its own. */
export function chartLookPatch(element: string, look: ChartLookPatch): ChartElementsPatch | null {
  if (element === 'chartArea') return { chartArea: look };
  if (element === 'plotArea') return { plotArea: look };
  if (element.startsWith('series.'))
    return { series: [{ index: Number(element.slice(7)), ...look }] };
  return null;
}

/** What an entry of the effects menu does to a part of a chart. */
export function chartEffectOf(cmd: SlideCommand): ChartLookPatch | null {
  if (cmd.cmd === 'setShapeEffect') return { effect: cmd.effect };
  if (cmd.cmd === 'clearShapeEffect') return { clearEffect: cmd.effect };
  if (cmd.cmd !== 'setThreeD' || !cmd.to.top) return null;
  return { bevel: cmd.to.top.preset === 'none' ? null : cmd.to.top.preset };
}

/** Can `element` go back to the chart style? */
export const chartResets = (element: string) =>
  /^(chartArea|plotArea|gridlines|series\.\d+)$/.test(element);

const ACCENTS = [1, 2, 3, 4, 5, 6] as const;

/** Fill and line of a style of the gallery. */
function lookPatch(element: string, id: string): ChartElementsPatch | null {
  const [kind, accent] = id.split(':') as [string, string];
  if (kind === 'line') return chartLinePatch(element, accent);
  if (kind === 'fill') return chartFillPatch(element, accent) ?? chartLinePatch(element, accent);
  // A light fill in a line of the colour.
  const fill = chartFillPatch(element, `${accent}/20/80`);
  const line = chartLinePatch(element, accent);
  if (!fill || !line) return fill ?? line;
  return element === 'chartArea'
    ? { chartArea: { ...fill.chartArea, ...line.chartArea } }
    : { series: [{ ...line.series![0]!, ...fill.series![0]! }] };
}

const WEIGHTS = [0.25, 0.5, 0.75, 1, 1.5, 2.25, 3, 4.5, 6];

/** The weights of a series' line, in points. */
function LineWeights({
  t,
  value,
  onPick,
}: {
  t: ChartStyleContext['t'];
  value: number;
  onPick: (points: number) => void;
}) {
  return (
    <div role="group" aria-label={t('slidePaint.weight')} className={styles.weights}>
      <strong>{t('slidePaint.weight')}</strong>
      {WEIGHTS.map((w) => (
        <button
          key={w}
          type="button"
          role="menuitemradio"
          aria-checked={value === w}
          data-testid={`chart-weight-${w}`}
          onClick={() => onPick(w)}
        >
          <span>{t('slideFormat.points', { n: w.toLocaleString() })}</span>
          <svg width="80" height="12" aria-hidden="true">
            <path d="M0 6h80" stroke="currentColor" strokeWidth={(w * 4) / 3} />
          </svg>
        </button>
      ))}
    </div>
  );
}

/** The dashes of a line. */
function LineDashes({
  t,
  value,
  onPick,
}: {
  t: ChartStyleContext['t'];
  value: string;
  onPick: (dash: string) => void;
}) {
  return (
    <div role="group" aria-label={t('slidePaint.dashes')} className={styles.weights}>
      <strong>{t('slidePaint.dashes')}</strong>
      {DASHES.map(([id, dash]) => (
        <button
          key={id}
          type="button"
          role="menuitemradio"
          aria-checked={value === id}
          aria-label={t(`slideFormat.dashes.${id}`)}
          title={t(`slideFormat.dashes.${id}`)}
          data-testid={`chart-dash-${id}`}
          onClick={() => onPick(id)}
        >
          <svg width="120" height="12" aria-hidden="true">
            <path
              d="M0 6h120"
              stroke="currentColor"
              strokeWidth="2"
              strokeDasharray={dash.replace(/\d+/g, (n) => String(Number(n) * 2)) || undefined}
            />
          </svg>
        </button>
      ))}
    </div>
  );
}

/** The theme's accents, for previews. */
function useAccents(load: PaletteLoader): string[] {
  const [colors, setColors] = useState<string[]>([]);
  useEffect(() => {
    let live = true;
    load().then(
      (p) => {
        if (live && p) setColors(p.theme.slice(4, 10).map((x) => `#${x.colors[0]!.rgb}`));
      },
      () => undefined,
    );
    return () => {
      live = false;
    };
  }, [load]);
  return colors;
}

function Look({ kind, color }: { kind: string; color: string | undefined }) {
  const c = color ?? 'var(--bo-border)';
  return (
    <span
      className={styles.chartLook}
      style={{
        borderColor: c,
        background:
          kind === 'fill'
            ? c
            : kind === 'light'
              ? `color-mix(in srgb, ${c} 20%, #ffffff)`
              : '#ffffff',
        color: kind === 'fill' ? '#ffffff' : '#262626',
      }}
    >
      Abc
    </span>
  );
}

interface Choice {
  id: string;
  label: string;
  preview: JSX.Element;
}

/** A strip of choices with all of them under its arrow. */
function Gallery({
  label,
  choices,
  testId,
  disabled,
  onPick,
}: {
  label: string;
  choices: Choice[];
  testId: string;
  disabled: boolean;
  onPick: (id: string) => void;
}) {
  return (
    <StyleStrip
      label={label}
      choices={choices}
      count={3}
      disabled={disabled}
      onPick={onPick}
      testId={testId}
    >
      {(close) => (
        <div className={styles.chartLooks}>
          {choices.map((x) => (
            <button
              key={x.id}
              type="button"
              role="menuitem"
              title={x.label}
              aria-label={x.label}
              data-look={x.id}
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                close();
                onPick(x.id);
              }}
            >
              {x.preview}
            </button>
          ))}
        </div>
      )}
    </StyleStrip>
  );
}

function ShapeLooks({ c, element, send }: GroupProps) {
  const accents = useAccents(c.palette ?? noPalette);
  const choices = ['line', 'fill', 'light'].flatMap((kind) =>
    ACCENTS.map((n) => ({
      id: `${kind}:accent${n}`,
      label: c.t(`slideObject.look.${kind}`, { n }),
      preview: <Look kind={kind} color={accents[n - 1]} />,
    })),
  );
  return (
    <Gallery
      label={c.t('slideStyles.shapeStyles')}
      choices={choices}
      testId="chart-shape-styles"
      disabled={!chartFillPatch(element, null) && !chartLinePatch(element, null)}
      onPick={(id) => send(lookPatch(element, id))}
    />
  );
}

function TextLooks({ c, send }: GroupProps) {
  const accents = useAccents(c.palette ?? noPalette);
  const choices = [
    { id: 'tx1', label: c.t('slideObject.look.textDark'), color: '#000000' },
    ...ACCENTS.map((n) => ({
      id: `accent${n}`,
      label: c.t('slideObject.look.text', { n }),
      color: accents[n - 1],
    })),
  ].map((x) => ({
    id: x.id,
    label: x.label,
    preview: (
      <span className={styles.chartLetter} style={{ color: x.color }}>
        A
      </span>
    ),
  }));
  return (
    <Gallery
      label={c.t('slideStyles.wordArtStyles')}
      choices={choices}
      testId="chart-text-styles"
      disabled={false}
      onPick={(id) => send({ text: { color: id } })}
    />
  );
}

const noPalette: PaletteLoader = () => Promise.resolve(null);

/** What the style groups need of an editor. */
export interface ChartStyleContext {
  t: (key: string, o?: Record<string, unknown>) => string;
  /** The elements of the selected chart. */
  elements: ChartElementsInfo | null;
  /** Colours of the file's theme. */
  palette?: PaletteLoader | undefined;
  apply: (patch: ChartElementsPatch) => void;
}

interface GroupProps {
  c: ChartStyleContext;
  /** The chart element picked. */
  element: string;
  send: (patch: ChartElementsPatch | null) => void;
}

/** Shape Styles and WordArt Styles of the Format tab of a chart. */
export function chartStyleGroups(c: ChartStyleContext, element: string): RibbonGroup[] {
  const { t, elements: info, apply } = c;
  const drop = (
    id: string,
    label: string,
    iconName: string,
    menu: RibbonItem[],
    extra: Partial<RibbonItem>,
  ): RibbonItem => ({
    id,
    label,
    iconName,
    menu,
    menuOnly: true,
    onSelect: () => undefined,
    ...extra,
  });
  const control = (
    id: string,
    label: string,
    render: JSX.Element,
    extra: Partial<RibbonItem> = {},
  ): RibbonItem => ({ id, label, onSelect: () => undefined, render, ...extra });
  const send = (patch: ChartElementsPatch | null) => {
    if (patch) apply(patch);
  };
  const color = (
    id: string,
    label: string,
    icon: string,
    enabled: boolean,
    none: string | undefined,
    onPick: (v: string | null) => void,
    more?: (close: () => void) => JSX.Element,
  ): RibbonItem => ({
    ...drop(id, label, '', [], {
      icon: <Icon name={icon} size={16} />,
      size: 'small',
      enabled: !!info && enabled,
      menuContent: (close) => (
        <ShapeColorMenu
          load={c.palette ?? noPalette}
          none={none}
          onPick={(x) => {
            close();
            onPick(x && chartColor(x));
          }}
        >
          {more?.(close)}
        </ShapeColorMenu>
      ),
    }),
    labelled: true,
  });
  const series = element.startsWith('series.');
  const area = element === 'chartArea';
  const own = series ? info?.series[Number(element.slice(7))] : undefined;
  const plot = element === 'plotArea';
  // Charts of the extended kinds have neither.
  const look = (series ? own : area ? info?.chartArea : plot ? info?.plotArea : undefined)?.look;
  const lineWidth =
    own?.look || own?.lineWidth ? (own.lineWidth ?? own.borderWidth ?? 0) : undefined;
  const dash = element === 'gridlines' ? info?.gridlines.dash : look?.dash;
  const dashed = element === 'gridlines' ? !!info : !!look && !plot;
  const sendDash = (id: string) => {
    const v = id === 'solid' ? null : id;
    send(
      element === 'gridlines' ? { gridlines: { dash: v } } : chartLookPatch(element, { dash: v }),
    );
  };
  const shadows = (id: string, on: boolean, pick: (on: boolean) => ChartElementsPatch) =>
    [false, true].map((x) => ({
      id: `${id}.${x ? 'on' : 'off'}`,
      label: t(x ? 'slideObject.shadow' : 'slideObject.noShadow'),
      size: 'small' as const,
      enabled: true,
      checked: on === x,
      onSelect: () => send(pick(x)),
    }));
  return [
    {
      id: 'chartShapeStyles',
      label: t('slideStyles.shapeStyles'),
      threeRows: true,
      smallColumns: true,
      items: [
        control(
          'chart.shapeStyles',
          t('slideStyles.shapeStyles'),
          <ShapeLooks c={c} element={info ? element : ''} send={send} />,
        ),
        color(
          'chart.shapeFill',
          t('slideRibbon.shapeFill'),
          'slide.fill',
          !!chartFillPatch(element, null),
          t('slideObject.automatic'),
          (v) => send(chartFillPatch(element, v)),
        ),
        color(
          'chart.shapeOutline',
          t('slideRibbon.shapeOutline'),
          'slide.outline',
          !!chartLinePatch(element, null),
          t('slideObject.automatic'),
          (v) => send(chartLinePatch(element, v)),
          (close) => (
            <>
              {typeof lineWidth === 'number' && (
                <LineWeights
                  t={t}
                  value={lineWidth}
                  onPick={(w) => {
                    close();
                    send({ series: [{ index: Number(element.slice(7)), lineWidth: w }] });
                  }}
                />
              )}
              {dashed && (
                <LineDashes
                  t={t}
                  value={dash ?? 'solid'}
                  onPick={(id) => {
                    close();
                    sendDash(id);
                  }}
                />
              )}
            </>
          ),
        ),
        drop(
          'chart.shapeEffects',
          t('slideRibbon.shapeEffects'),
          'slide.effects',
          [],
          {
            size: 'small',
            labelled: true,
            enabled: !!look,
            menuContent: (close) => (
              <EffectsMenu
                c={{
                  t,
                  palette: c.palette,
                  exec: () => undefined,
                  run: (cmd) => {
                    const change = chartEffectOf(cmd);
                    if (change) send(chartLookPatch(element, change));
                  },
                }}
                of="chart"
                close={close}
              />
            ),
          },
        ),
      ],
    },
    {
      id: 'chartTextStyles',
      label: t('slideStyles.wordArtStyles'),
      threeRows: true,
      smallColumns: true,
      items: [
        control(
          'chart.textStyles',
          t('slideStyles.wordArtStyles'),
          <TextLooks c={c} element={element} send={send} />,
          { enabled: !!info },
        ),
        // Icons only, as the names of Arrange need the width.
        {
          ...color(
            'chart.textFill',
            t('slideObject.textFill'),
            'format.fontColor',
            true,
            t('slideObject.automatic'),
            (v) => send({ text: { color: v } }),
          ),
          labelled: false,
        },
        {
          ...color(
            'chart.textOutline',
            t('slideObject.textOutline'),
            'slide.outline',
            true,
            t('slideRibbon.noOutline'),
            (v) => send({ text: { line: v } }),
          ),
          labelled: false,
        },
        drop(
          'chart.textEffects',
          t('slideObject.textEffects'),
          'format.textEffects',
          shadows('chart.textShadow', !!info?.text?.shadow, (shadow) => ({ text: { shadow } })),
          { size: 'small', enabled: !!info },
        ),
      ],
    },
  ];
}
