/**
 * Pictures of the menus and dialogs of the Layout tab, drawn from the values they stand for: a
 * page with its text area, its columns, the sheet of a paper size, where a break goes on.
 */
import type { ReactNode } from 'react';

const LINE = '#5b6472';
const TEXT = '#9fb7dd';
const MARK = '#c55a11';

function Svg({
  w = 40,
  h = 48,
  shown = w,
  children,
}: {
  w?: number;
  h?: number;
  /** Width on the screen. */
  shown?: number;
  children: ReactNode;
}) {
  return (
    <svg viewBox={`0 0 ${w} ${h}`} width={shown} height={(h * shown) / w} aria-hidden="true">
      {children}
    </svg>
  );
}

function Lines({
  x,
  y,
  w,
  h,
  color = TEXT,
}: {
  x: number;
  y: number;
  w: number;
  h: number;
  color?: string;
}) {
  const rows = [];
  for (let at = y; at <= y + h - 1.5; at += 4) rows.push(at);
  return rows.map((at) => <rect key={at} x={x} y={at} width={w} height="1.5" fill={color} />);
}

/** The text area of a page with these margins (twips: top, bottom, left, right). */
export function MarginsPicture({
  margins: [top, bottom, left, right],
  facing = false,
  star = false,
}: {
  margins: readonly [number, number, number, number];
  /** Two pages; left and right are inside and outside. */
  facing?: boolean;
  star?: boolean;
}) {
  // A letter page of 28 × 36 px.
  const k = 28 / 12240;
  const page = (x: number, l: number, r: number) => (
    <g key={x} transform={`translate(${x} 6)`}>
      <rect width="28" height="36" fill="#fff" stroke={LINE} />
      <rect
        x={l * k}
        y={top * k}
        width={Math.max(2, 28 - (l + r) * k)}
        height={Math.max(2, 36 - (top + bottom) * k)}
        fill="#e4ecf8"
      />
      <Lines
        x={l * k + 1}
        y={top * k + 1.5}
        w={Math.max(1, 26 - (l + r) * k)}
        h={33 - (top + bottom) * k}
      />
    </g>
  );
  return (
    <Svg w={facing ? 64 : 40} shown={facing ? 48 : 40}>
      {facing ? [page(3.5, right, left), page(32.5, left, right)] : page(6, left, right)}
      {star && (
        <path
          d="M20 15l2.7 5.7 6.2.8-4.6 4.2 1.2 6.1-5.5-3-5.5 3 1.2-6.1-4.6-4.2 6.2-.8z"
          fill="#e0a030"
          stroke="#fff"
        />
      )}
    </Svg>
  );
}

/** A sheet in the proportions of a paper (twips), its corner turned. */
export function PaperPicture({ width, height }: { width: number; height: number }) {
  const k = Math.min(30 / 15840, 34 / Math.max(width, height));
  const [w, h] = [width * k, height * k];
  const c = Math.min(6, w / 3);
  return (
    <Svg w={36} h={40}>
      <g transform={`translate(${(36 - w) / 2} ${(40 - h) / 2})`}>
        <path d={`M0 0h${w - c}l${c} ${c}v${h - c}h${-w}z`} fill="#fff" stroke={LINE} />
        <path d={`M${w - c} 0v${c}h${c}`} fill="#e4ecf8" stroke={LINE} />
      </g>
    </Svg>
  );
}

/** Lines of text in columns with these widths and gaps, in any unit. */
export function ColumnsPicture({
  columns,
}: {
  columns: readonly { width: number; space: number }[];
}) {
  const total = columns.reduce((n, c) => n + c.width + c.space, 0) || 1;
  // A gap stays visible at this size.
  const k = 24 / total;
  const at = columns.map((_, i) =>
    columns.slice(0, i).reduce((n, c) => n + (c.width + c.space) * k, 0),
  );
  return (
    <Svg w={36} h={40}>
      <rect x="3" y="2" width="30" height="36" fill="#fff" stroke={LINE} />
      {columns.map((c, i) => (
        <Lines key={i} x={6 + at[i]!} y={6} w={Math.max(2, c.width * k)} h={30} color="#6f8fc4" />
      ))}
    </Svg>
  );
}

/** Two pages, one below the other: the end of the first, the start of the second. */
function TwoPages({ number, section }: { number?: [string, string]; section?: boolean }) {
  return (
    <>
      <path d="M7 3v17h26V3" fill="#fff" stroke={LINE} />
      <path d="M7 45V27h26v18" fill="#fff" stroke={LINE} />
      {number ? (
        <g fill={LINE} fontSize="10" fontFamily="sans-serif" textAnchor="middle">
          <text x="20" y="15">
            {number[0]}
          </text>
          <text x="20" y="40" fill={MARK}>
            {number[1]}
          </text>
        </g>
      ) : (
        <>
          <Lines x={11} y={6} w={18} h={10} />
          <Lines x={11} y={32} w={18} h={10} color={section ? MARK : TEXT} />
        </>
      )}
      <path d="M4 23.5h32" stroke={MARK} strokeDasharray="3 2" />
    </>
  );
}

/** Where the text goes on after a break of Layout › Breaks. */
export function BreakPicture({ kind }: { kind: string }) {
  const sheet = <rect x="5" y="3" width="30" height="42" fill="#fff" stroke={LINE} />;
  switch (kind) {
    case 'page':
      return (
        <Svg>
          <TwoPages />
        </Svg>
      );
    case 'column':
      return (
        <Svg>
          {sheet}
          <Lines x={9} y={8} w={9} h={18} />
          <Lines x={22} y={8} w={9} h={30} />
          <path d="M9 29h9" stroke={MARK} strokeDasharray="2 1.5" />
          <path d="M13.5 33v6h6V12" fill="none" stroke={MARK} />
          <path d="M17.5 14l2-3 2 3z" fill={MARK} />
        </Svg>
      );
    case 'textWrapping':
      return (
        <Svg>
          {sheet}
          <Lines x={9} y={8} w={22} h={6} />
          <rect x="19" y="18" width="12" height="11" fill="#e4ecf8" stroke={LINE} />
          <Lines x={9} y={19} w={7} h={6} />
          <Lines x={9} y={34} w={22} h={8} color={MARK} />
        </Svg>
      );
    case 'continuous':
      return (
        <Svg>
          {sheet}
          <Lines x={9} y={8} w={22} h={13} />
          <path d="M5 23.5h30" stroke={MARK} strokeDasharray="3 2" />
          <Lines x={9} y={28} w={22} h={14} color={MARK} />
        </Svg>
      );
    case 'evenPage':
      return (
        <Svg>
          <TwoPages number={['2', '4']} section />
        </Svg>
      );
    case 'oddPage':
      return (
        <Svg>
          <TwoPages number={['1', '3']} section />
        </Svg>
      );
    default:
      return (
        <Svg>
          <TwoPages section />
        </Svg>
      );
  }
}
