import type { SlideChartKind } from '@blueoffice/platform';
import type { ReactNode } from 'react';

/** Colours of the three series in the little charts. */
const C = ['#3b78c9', '#e8833a', '#9aa3ad'] as const;
const DARK = ['#2a5a9c', '#b8611f', '#737c86'] as const;
const AXIS = '#8a929b';

const W = 48;
const H = 36;
/** Values of three series over three categories, 0–1. */
const V = [
  [0.45, 0.7, 0.55],
  [0.65, 0.4, 0.8],
  [0.3, 0.55, 0.4],
] as const;

const axes = <path d="M5 3V32H46" fill="none" stroke={AXIS} strokeWidth={1} />;

type Stack = 'none' | 'stacked' | 'percent';

/** Heights of the series of category `c`, scaled to a full plot of 1. */
function parts(c: number, stack: Stack): number[] {
  const v = V.map((s) => s[c]!);
  if (stack === 'none') return v;
  const sum = v.reduce((a, b) => a + b, 0);
  return v.map((x) => x / (stack === 'percent' ? sum : 2));
}

type Solid = 'box' | 'cylinder' | 'cone' | 'pyramid';

/** Columns (or bars, lying) of the plot; `depth` draws them as solids. */
function columns(stack: Stack, lying: boolean, solid?: Solid): ReactNode {
  const len = lying ? 38 : 27;
  const out: ReactNode[] = [];
  for (let c = 0; c < 3; c++) {
    let at = 0;
    parts(c, stack).forEach((v, s) => {
      const thick = stack === 'none' ? 3.6 : 8;
      const across =
        (lying ? 3.5 : 7.5) + c * (lying ? 9.5 : 13) + (stack === 'none' ? s * 3.6 : 1);
      const long = Math.max(v * len, 1.5);
      const from = stack === 'none' ? 0 : at;
      at += long;
      const [x, y, w, h] = lying
        ? [5.5 + from, across, long, stack === 'none' ? 2.6 : 6.5]
        : [across, 31.5 - from - long, thick, long];
      const key = `${c}-${s}`;
      if (solid === 'cone' || solid === 'pyramid') {
        out.push(
          <path key={key} d={`M${x} ${y + h}L${x + w / 2} ${y}L${x + w} ${y + h}Z`} fill={C[s]} />,
        );
        if (solid === 'pyramid')
          out.push(
            <path
              key={`${key}d`}
              d={`M${x + w / 2} ${y}L${x + w} ${y + h}H${x + w * 0.6}Z`}
              fill={DARK[s]}
            />,
          );
        return;
      }
      out.push(<rect key={key} x={x} y={y} width={w} height={h} fill={C[s]} />);
      if (solid === 'cylinder') {
        out.push(
          <ellipse key={`${key}t`} cx={x + w / 2} cy={y} rx={w / 2} ry={1.2} fill={DARK[s]} />,
        );
      } else if (solid) {
        const d = 1.6;
        out.push(
          <path
            key={`${key}d`}
            d={`M${x} ${y}l${d} ${-d}h${w}v${h}l${-d} ${d}v${-h}z`}
            fill={DARK[s]}
          />,
        );
      }
    });
  }
  return out;
}

/** Lines (with `marks` at their points) or areas of three series. */
function curves(stack: Stack, area: boolean, deep: boolean, marks = false): ReactNode {
  const xs = [7, 26, 45];
  const base = [0, 0, 0];
  const out: ReactNode[] = [];
  V.forEach((_, s) => {
    const low = [...base];
    const top = xs.map((_x, c) => {
      const v = parts(c, stack)[s]!;
      if (stack === 'none') return v;
      base[c]! += v;
      return base[c]!;
    });
    const y = (v: number) => 31.5 - v * 27;
    const line = xs.map((x, c) => `${c ? 'L' : 'M'}${x} ${y(top[c]!)}`).join('');
    if (area) {
      const back = [...xs]
        .reverse()
        .map((x, i) => `L${x} ${y(stack === 'none' ? 0 : low[2 - i]!)}`);
      out.push(
        <path
          key={s}
          d={`${line}${back.join('')}Z`}
          fill={C[s]}
          stroke={deep ? DARK[s] : undefined}
          fillOpacity={stack === 'none' ? 0.8 : 1}
        />,
      );
    } else {
      out.push(<path key={s} d={line} fill="none" stroke={C[s]} strokeWidth={deep ? 3.5 : 2} />);
      if (deep)
        out.push(<path key={`${s}d`} d={line} fill="none" stroke={DARK[s]} strokeWidth={1} />);
      if (marks)
        xs.forEach((x, c) =>
          out.push(<circle key={`${s}m${c}`} cx={x} cy={y(top[c]!)} r={2.4} fill={C[s]} />),
        );
    }
  });
  return out;
}

/** Points of two series over numbers, joined by straight or smooth lines. */
function scatter(line: 'none' | 'straight' | 'smooth', marks: boolean): ReactNode {
  const list = [
    [
      [9, 25],
      [18, 14],
      [29, 19],
      [42, 6],
    ],
    [
      [11, 12],
      [22, 26],
      [33, 28],
      [41, 17],
    ],
  ] as const;
  return list.map((p, s) => {
    const d = p
      .map(([x, y], i) => {
        const [px, py] = p[i - 1] ?? [x, y];
        if (!i) return `M${x} ${y}`;
        const mid = (px + x) / 2;
        return line === 'smooth' ? `C${mid} ${py} ${mid} ${y} ${x} ${y}` : `L${x} ${y}`;
      })
      .join('');
    return (
      <g key={s}>
        {line !== 'none' && <path d={d} fill="none" stroke={C[s]} strokeWidth={1.8} />}
        {marks && p.map(([x, y]) => <circle key={x} cx={x} cy={y} r={2.6} fill={C[s]} />)}
      </g>
    );
  });
}

const BUBBLES = [
  [14, 22, 6.5, 0],
  [27, 13, 4, 1],
  [38, 20, 5.2, 2],
] as const;

/** Columns (or areas) with lines over them; `second` adds the axis on the right. */
function combo(kind: 'line' | 'second' | 'area' | 'custom'): ReactNode {
  const bars = (c: number) =>
    [16, 21, 11].map((h, i) => (
      <rect key={`b${i}`} x={9 + i * 13} y={31.5 - h} width={7} height={h} fill={C[c]} />
    ));
  if (kind === 'area')
    return (
      <>
        <path d="M6 31.5V13L19 18L32 8L45 14V31.5Z" fill={C[0]} />
        {bars(1)}
      </>
    );
  return (
    <>
      {bars(0)}
      {kind === 'second' && <path d="M46 3V32" stroke={C[1]} strokeWidth={1.4} />}
      <path d="M8 18L19 8L32 14L43 5" fill="none" stroke={C[1]} strokeWidth={2.2} />
      {kind === 'custom' && (
        <path d="M33 33l1-4L42 21l3 3L37 32z" fill="#fff" stroke={DARK[2]} strokeWidth={1.2} />
      )}
    </>
  );
}

/** Sector (or ring part) between two angles, in turns from the top. */
function sector(cx: number, cy: number, r: number, a: number, b: number, hole = 0): string {
  const at = (t: number, q: number) => {
    const w = 2 * Math.PI * (t - 0.25);
    return `${(cx + q * Math.cos(w)).toFixed(2)} ${(cy + q * Math.sin(w)).toFixed(2)}`;
  };
  const big = b - a > 0.5 ? 1 : 0;
  const outer = `M${at(a, r)}A${r} ${r} 0 ${big} 1 ${at(b, r)}`;
  return hole
    ? `${outer}L${at(b, hole)}A${hole} ${hole} 0 ${big} 0 ${at(a, hole)}Z`
    : `${outer}L${cx} ${cy}Z`;
}

const SHARES = [0, 0.45, 0.75, 1];

function pie(cx: number, r: number, hole: number, apart: number): ReactNode {
  return C.map((c, i) => {
    const mid = 2 * Math.PI * ((SHARES[i]! + SHARES[i + 1]!) / 2 - 0.25);
    return (
      <path
        key={i}
        d={sector(cx, 18, r, SHARES[i]!, SHARES[i + 1]!, hole)}
        fill={c}
        stroke="#fff"
        strokeWidth={0.6}
        transform={`translate(${apart * Math.cos(mid)} ${apart * Math.sin(mid)})`}
      />
    );
  });
}

/** A pie seen from above at an angle, with its edge. */
const deepPie = (apart: number) => (
  <>
    <path d="M9 18v5a15 9 0 0 0 30 0v-5z" fill={DARK[0]} />
    <g transform="translate(0 7.2) scale(1 .6)">{pie(24, 15, 0, apart)}</g>
  </>
);

function ofPie(bars: boolean): ReactNode {
  return (
    <>
      <path d="M22 9L34 11M22 27L34 26" stroke={AXIS} strokeWidth={0.8} />
      {pie(15, 11, 0, 0)}
      {bars ? (
        <>
          <rect x={34} y={11} width={8} height={8} fill={C[1]} />
          <rect x={34} y={19} width={8} height={7} fill={C[2]} />
        </>
      ) : (
        <>
          <path d={sector(38, 18, 7, 0, 0.6)} fill={C[1]} />
          <path d={sector(38, 18, 7, 0.6, 1)} fill={C[2]} />
        </>
      )}
    </>
  );
}

function radar(filled: boolean, marks: boolean): ReactNode {
  const pts = (r: readonly number[]) =>
    r.map((q, i) => {
      const w = 2 * Math.PI * (i / r.length - 0.25);
      return [24 + 15 * q * Math.cos(w), 19 + 15 * q * Math.sin(w)] as const;
    });
  const poly = (r: readonly number[]) =>
    pts(r)
      .map((p) => p.join(','))
      .join(' ');
  const series = [
    [0.9, 0.6, 0.8, 0.5, 0.7],
    [0.5, 0.8, 0.4, 0.75, 0.4],
  ];
  return (
    <>
      {[1, 0.5].map((q) => (
        <polygon
          key={q}
          points={poly([q, q, q, q, q])}
          fill="none"
          stroke={AXIS}
          strokeWidth={0.7}
        />
      ))}
      {series.map((s, i) => (
        <polygon
          key={`s${i}`}
          points={poly(s)}
          fill={filled ? C[i] : 'none'}
          fillOpacity={0.75}
          stroke={C[i]}
          strokeWidth={1.6}
        />
      ))}
      {marks &&
        series.flatMap((s, i) =>
          pts(s).map(([x, y], j) => (
            <circle key={`m${i}-${j}`} cx={x} cy={y} r={1.6} fill={C[i]} />
          )),
        )}
    </>
  );
}

function stock(volume: boolean, updown: boolean): ReactNode {
  const days = [
    [6, 22, 10, 18],
    [4, 18, 7, 14],
    [9, 24, 12, 21],
    [5, 17, 8, 13],
  ] as const;
  return (
    <>
      {axes}
      {days.map(([hi, lo, a, b], i) => {
        const x = 11 + i * 10;
        return (
          <g key={i}>
            {volume && (
              <rect
                x={x - 3}
                y={31.5 - 4 - (i % 3) * 3}
                width={6}
                height={4 + (i % 3) * 3}
                fill={C[0]}
              />
            )}
            <path d={`M${x} ${hi}V${lo}`} stroke={AXIS} strokeWidth={1.4} />
            {updown ? (
              <rect
                x={x - 2.5}
                y={a}
                width={5}
                height={b - a}
                fill={i % 2 ? DARK[2] : '#fff'}
                stroke={DARK[2]}
              />
            ) : (
              <path d={`M${x} ${b}h3.5`} stroke={C[1]} strokeWidth={2} />
            )}
          </g>
        );
      })}
    </>
  );
}

const boxes = (list: readonly (readonly [number, number, number, number, number])[]) =>
  list.map(([x, y, w, h, c], i) => (
    <rect key={i} x={x} y={y} width={w} height={h} fill={C[c]} stroke="#fff" strokeWidth={0.8} />
  ));

const surface = (above: boolean, wire = false) => (
  <>
    {!above && axes}
    {[0, 1, 2, 3].map((r) =>
      [0, 1, 2].map((c) => (
        <path
          key={`${r}${c}`}
          d={
            above
              ? `M${5 + r * 9.5} ${3 + c * 10}h9.5v10h-9.5z`
              : `M${6 + r * 8 + c * 2.5} ${26 - c * 6 - ((r * 7) % 9)}l8 ${r % 2 ? 4 : -5}l2.5 -6l-8 ${r % 2 ? -4 : 5}z`
          }
          fill={wire ? 'none' : C[(r + c) % 3]}
          stroke={wire ? C[(r + c) % 3] : '#fff'}
          strokeWidth={wire ? 1 : 0.6}
        />
      )),
    )}
  </>
);

function drawing(kind: SlideChartKind): ReactNode {
  switch (kind) {
    case 'column':
      return [axes, columns('none', false)];
    case 'stackedColumn':
      return [axes, columns('stacked', false)];
    case 'percentColumn':
      return [axes, columns('percent', false)];
    case 'column3D':
    case 'clusteredColumn3D':
      return [axes, columns('none', false, 'box')];
    case 'stackedColumn3D':
      return [axes, columns('stacked', false, 'box')];
    case 'percentColumn3D':
      return [axes, columns('percent', false, 'box')];
    case 'cylinder3D':
      return [axes, columns('none', false, 'cylinder')];
    case 'cone3D':
      return [axes, columns('none', false, 'cone')];
    case 'pyramid3D':
      return [axes, columns('none', false, 'pyramid')];
    case 'bar':
      return [axes, columns('none', true)];
    case 'stackedBar':
      return [axes, columns('stacked', true)];
    case 'percentBar':
      return [axes, columns('percent', true)];
    case 'bar3D':
      return [axes, columns('none', true, 'box')];
    case 'stackedBar3D':
      return [axes, columns('stacked', true, 'box')];
    case 'percentBar3D':
      return [axes, columns('percent', true, 'box')];
    case 'line':
      return [axes, curves('none', false, false)];
    case 'stackedLine':
      return [axes, curves('stacked', false, false)];
    case 'percentLine':
      return [axes, curves('percent', false, false)];
    case 'line3D':
      return [axes, curves('none', false, true)];
    case 'area':
      return [axes, curves('none', true, false)];
    case 'stackedArea':
      return [axes, curves('stacked', true, false)];
    case 'percentArea':
      return [axes, curves('percent', true, false)];
    case 'area3D':
      return [axes, curves('none', true, true)];
    case 'stackedArea3D':
      return [axes, curves('stacked', true, true)];
    case 'percentArea3D':
      return [axes, curves('percent', true, true)];
    case 'pie':
      return pie(24, 15, 0, 0);
    case 'explodedPie':
      return pie(24, 13, 0, 2.5);
    case 'doughnut':
      return pie(24, 15, 8, 0);
    case 'pie3D':
      return deepPie(0);
    case 'explodedPie3D':
      return deepPie(2.5);
    case 'pieOfPie':
      return ofPie(false);
    case 'barOfPie':
      return ofPie(true);
    case 'radar':
      return radar(false, false);
    case 'radarMarker':
      return radar(false, true);
    case 'radarFilled':
      return radar(true, false);
    case 'stock':
      return stock(false, false);
    case 'stockUpDown':
      return stock(false, true);
    case 'stockVolume':
      return stock(true, false);
    case 'stockVolumeUpDown':
      return stock(true, true);
    case 'surface':
      return surface(true);
    case 'surface3D':
      return surface(false);
    case 'surfaceWireframe3D':
      return surface(false, true);
    case 'lineMarker':
      return [axes, curves('none', false, false, true)];
    case 'stackedLineMarker':
      return [axes, curves('stacked', false, false, true)];
    case 'percentLineMarker':
      return [axes, curves('percent', false, false, true)];
    case 'scatter':
      return [axes, scatter('none', true)];
    case 'scatterSmoothMarker':
      return [axes, scatter('smooth', true)];
    case 'scatterSmooth':
      return [axes, scatter('smooth', false)];
    case 'scatterLinesMarker':
      return [axes, scatter('straight', true)];
    case 'scatterLines':
      return [axes, scatter('straight', false)];
    case 'bubble':
      return [
        axes,
        BUBBLES.map(([x, y, r, s]) => (
          <circle key={x} cx={x} cy={y} r={r} fill={C[s]} fillOpacity={0.8} />
        )),
      ];
    case 'combo':
      return [axes, combo('line')];
    case 'comboSecondary':
      return [axes, combo('second')];
    case 'comboAreaColumn':
      return [axes, combo('area')];
    case 'comboCustom':
      return [axes, combo('custom')];
    case 'waterfall':
      return [
        axes,
        boxes([
          [7, 16, 6, 15.5, 0],
          [14.5, 9, 6, 7, 0],
          [22, 9, 6, 9, 1],
          [29.5, 6, 6, 12, 0],
          [37, 6, 6, 25.5, 2],
        ]),
      ];
    case 'treemap':
      return boxes([
        [4, 4, 22, 28, 0],
        [26, 4, 18, 15, 1],
        [26, 19, 10, 13, 2],
        [36, 19, 8, 13, 1],
      ]);
    case 'sunburst':
      return [
        pie(24, 9, 3.5, 0),
        [0, 0.2, 0.45, 0.6, 0.75].map((a, i, l) => (
          <path
            key={a}
            d={sector(24, 18, 15.5, a, l[i + 1] ?? 0.9, 9.5)}
            fill={C[a < 0.45 ? 0 : a < 0.75 ? 1 : 2]}
            fillOpacity={0.7}
            stroke="#fff"
            strokeWidth={0.6}
          />
        )),
      ];
    case 'histogram':
      return [
        axes,
        boxes([
          [6, 22, 7.5, 9.5, 0],
          [13.5, 12, 7.5, 19.5, 0],
          [21, 6, 7.5, 25.5, 0],
          [28.5, 15, 7.5, 16.5, 0],
          [36, 25, 7.5, 6.5, 0],
        ]),
      ];
    case 'pareto':
      return [
        axes,
        boxes([
          [6, 8, 7.5, 23.5, 0],
          [13.5, 15, 7.5, 16.5, 0],
          [21, 20, 7.5, 11.5, 0],
          [28.5, 25, 7.5, 6.5, 0],
          [36, 28, 7.5, 3.5, 0],
        ]),
        <path key="l" d="M9 22L17 13L25 8L32 6L40 5" fill="none" stroke={C[1]} strokeWidth={2} />,
      ];
    case 'boxWhisker':
      return [
        axes,
        [12, 25, 38].map((x, i) => (
          <g key={x} stroke={DARK[i]} strokeWidth={1.2}>
            <path
              d={`M${x} ${6 + i * 2}V${28 - i * 2}M${x - 3} ${6 + i * 2}h6M${x - 3} ${28 - i * 2}h6`}
            />
            <rect x={x - 4} y={11 + i} width={8} height={11 - i} fill={C[i]} />
            <path d={`M${x - 4} ${16 + i}h8`} stroke="#fff" />
          </g>
        )),
      ];
    case 'funnel':
      return boxes([
        [4, 4, 40, 6.5, 0],
        [9, 11, 30, 6.5, 0],
        [14, 18, 20, 6.5, 0],
        [18, 25, 12, 6.5, 0],
      ]);
    default:
      return [axes, columns('none', false)];
  }
}

/** A little chart of the kind, our own drawing. */
export function ChartKindIcon({ kind, width = W }: { kind: SlideChartKind; width?: number }) {
  const d = drawing(kind);
  return (
    <svg width={width} height={(width * H) / W} viewBox={`0 0 ${W} ${H}`} aria-hidden="true">
      {Array.isArray(d) ? d.map((x, i) => <g key={i}>{x as ReactNode}</g>) : d}
    </svg>
  );
}

/** Recently used charts: a clock, our own drawing. */
export function RecentIcon() {
  return (
    <svg width={24} height={(24 * H) / W} viewBox={`0 0 ${W} ${H}`} aria-hidden="true">
      <circle cx={24} cy={18} r={14.5} fill="#fff" stroke={DARK[0]} strokeWidth={2.4} />
      <path d="M24 9v9.5l7 4" fill="none" stroke={C[1]} strokeWidth={3} strokeLinecap="round" />
    </svg>
  );
}

/** Saved templates: a page holding a chart, our own drawing. */
export function TemplatesIcon() {
  return (
    <svg width={24} height={(24 * H) / W} viewBox={`0 0 ${W} ${H}`} aria-hidden="true">
      <path d="M10 1.5h20l8 8v24.5H10z" fill="#fff" stroke={DARK[0]} strokeWidth={2} />
      <path d="M30 1.5v8h8" fill="none" stroke={DARK[0]} strokeWidth={2} />
      <path d="M16 29V20h4v9zM22 29V14h4v15zM28 29v-6h4v6z" fill={C[0]} />
    </svg>
  );
}
