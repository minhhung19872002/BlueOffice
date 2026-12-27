/**
 * Over the tables of the slide: their gridlines where no border is drawn, the lines between
 * columns and rows to drag, the table pen and the eraser. Geometry comes from the engine
 * (`tableGrids`, slide points).
 */
import type { SlideCommand, SlideEditResult, SlideTableGrid } from '@blueoffice/platform';
import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react';
import type { TableTools } from './tableTabs';
import styles from './tableTabs.module.css';

type Point = [number, number];

/** Where the lines of a side are, from the corner of the table. */
export function edgesOf(sizes: readonly number[]): number[] {
  const out = [0];
  for (const v of sizes) out.push(out[out.length - 1]! + v);
  return out;
}

/** The cell edge of `g` within `reach` of `p`: a line inside the table. */
export function edgeAt(
  g: SlideTableGrid,
  p: Point,
  reach: number,
): { column: boolean; index: number; at: number } | null {
  const xs = edgesOf(g.cols);
  const ys = edgesOf(g.rows);
  const [x, y] = [p[0] - g.at[0], p[1] - g.at[1]];
  const track = (edges: number[], v: number) =>
    edges.findIndex((e, i) => i + 1 < edges.length && v >= e && v < edges[i + 1]!);
  const [col, row] = [track(xs, x), track(ys, y)];
  if (col < 0 || row < 0) return null;
  const near = (edges: number[], v: number) => {
    let best: { line: number; far: number } | null = null;
    edges.slice(1, -1).forEach((e, i) => {
      const far = Math.abs(e - v);
      if (far <= reach && (!best || far < best.far)) best = { line: i + 1, far };
    });
    return best as { line: number; far: number } | null;
  };
  const [a, b] = [near(xs, x), near(ys, y)];
  if (a && (!b || a.far <= b.far)) return { column: true, index: a.line - 1, at: row };
  return b ? { column: false, index: b.line - 1, at: col } : null;
}

const has = (g: SlideTableGrid, [x, y]: Point, reach: number) => {
  const w = g.cols.reduce((a, b) => a + b, 0);
  const h = g.rows.reduce((a, b) => a + b, 0);
  return (
    x >= g.at[0] - reach &&
    x <= g.at[0] + w + reach &&
    y >= g.at[1] - reach &&
    y <= g.at[1] + h + reach
  );
};

export function TableLines({
  slide,
  width,
  edit,
  tools,
  run,
  labels,
}: {
  slide: { width: number; height: number };
  /** Displayed width, CSS pixels. */
  width: number;
  edit: SlideEditResult;
  tools: TableTools;
  run: (cmd: SlideCommand) => void;
  labels: { draw: string; erase: string };
}) {
  const svg = useRef<SVGSVGElement>(null);
  const { tool, setTool, pen, gridlines } = tools;
  const [line, setLine] = useState<{
    id: number;
    column: boolean;
    index: number;
    from: number;
    to: number;
  } | null>(null);
  const [stroke, setStroke] = useState<{ from: Point; to: Point } | null>(null);
  useEffect(() => {
    if (!tool) return undefined;
    svg.current?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      e.stopPropagation();
      setTool(null);
    };
    window.addEventListener('keydown', onKey, true);
    return () => window.removeEventListener('keydown', onKey, true);
  }, [tool, setTool]);
  const grids = edit.tableGrids ?? [];
  const scale = slide.width > 0 ? width / slide.width : 1;
  const reach = 5 / scale;
  const at = (e: ReactPointerEvent<SVGElement>): Point => {
    const r = (e.currentTarget.ownerSVGElement ?? e.currentTarget).getBoundingClientRect();
    if (!r.width || !r.height) return [0, 0];
    return [
      ((e.clientX - r.left) / r.width) * slide.width,
      ((e.clientY - r.top) / r.height) * slide.height,
    ];
  };
  const own = tool === null ? grids.find((g) => g.id === edit.tableFormat?.id) : undefined;
  const capture = (e: ReactPointerEvent<SVGElement>) => {
    e.preventDefault();
    e.stopPropagation();
    e.currentTarget.setPointerCapture?.(e.pointerId);
  };
  const erasing = tool === 'erase' && stroke;
  const erased = erasing
    ? grids.flatMap((g) => {
        const edge = edgeAt(g, stroke.to, reach);
        return edge ? [{ g, edge }] : [];
      })[0]
    : undefined;

  const finish = (from: Point, to: Point) => {
    if (tool === 'erase') {
      for (const g of grids) {
        const edge = edgeAt(g, to, reach);
        if (edge) {
          run({ cmd: 'tableEraseLine', id: g.id, ...edge });
          return;
        }
      }
      return;
    }
    const g = grids.find((x) => has(x, from, reach)) ?? grids.find((x) => has(x, to, reach));
    if (g) {
      run({ cmd: 'tableDraw', id: g.id, from, to, pen });
      return;
    }
    // Beside the tables: a rectangle becomes a table of one cell.
    const [w, h] = [Math.abs(to[0] - from[0]), Math.abs(to[1] - from[1])];
    if (w > 12 && h > 12) {
      const rect = { x: Math.min(from[0], to[0]), y: Math.min(from[1], to[1]), w, h };
      run({ cmd: 'insertTable', rows: 1, cols: 1, rect });
    }
  };

  // `index` -1: the left or the upper border.
  const grip = (g: SlideTableGrid, column: boolean, index: number) => {
    const [xs, ys] = [edgesOf(g.cols), edgesOf(g.rows)];
    const v = (column ? xs : ys)[index + 1]!;
    const end = column ? ys[ys.length - 1]! : xs[xs.length - 1]!;
    const [x0, y0] = g.at;
    const mine = line?.column === column && line.index === index ? line : null;
    return (
      <line
        key={`${column ? 'c' : 'r'}${index}`}
        className={styles.grip}
        data-testid={`table-line-${column ? 'col' : 'row'}-${index < 0 ? 'start' : index}`}
        style={{ cursor: column ? 'col-resize' : 'row-resize' }}
        x1={column ? x0 + v : x0}
        x2={column ? x0 + v : x0 + end}
        y1={column ? y0 : y0 + v}
        y2={column ? y0 + end : y0 + v}
        vectorEffect="non-scaling-stroke"
        onPointerDown={(e) => {
          if (e.button !== 0) return;
          capture(e);
          const p = at(e)[column ? 0 : 1];
          setLine({ id: g.id, column, index, from: p, to: p });
        }}
        onPointerMove={(e) => {
          if (mine) setLine({ ...mine, to: at(e)[column ? 0 : 1] });
        }}
        onPointerUp={(e) => {
          if (!mine) return;
          e.stopPropagation();
          setLine(null);
          const by = at(e)[column ? 0 : 1] - mine.from;
          if (Math.abs(by) * scale < 1) return;
          run({
            cmd: 'tableMoveLine',
            id: g.id,
            column,
            ...(index < 0 ? { index: 0, by, outer: true } : { index, by }),
          });
        }}
        onPointerCancel={() => setLine(null)}
        onDoubleClick={(e) => {
          e.stopPropagation();
          if (column && index >= 0) run({ cmd: 'tableFitColumn', id: g.id, index });
        }}
      />
    );
  };
  const movingAt = line && own ? (line.column ? own.at[0] : own.at[1]) : 0;
  const moved =
    line && own
      ? movingAt +
        edgesOf(line.column ? own.cols : own.rows)[line.index + 1]! +
        (line.to - line.from)
      : null;
  return (
    <svg
      ref={svg}
      className={styles.lines}
      width={width}
      height={slide.height * scale}
      viewBox={`0 0 ${slide.width} ${slide.height}`}
      data-testid="table-lines"
      data-tool={tool ?? undefined}
      tabIndex={tool ? 0 : undefined}
      role={tool ? 'application' : undefined}
      aria-label={tool ? labels[tool] : undefined}
      aria-hidden={tool ? undefined : true}
      onPointerDown={
        tool
          ? (e) => {
              if (e.button !== 0) return;
              capture(e);
              setStroke({ from: at(e), to: at(e) });
            }
          : undefined
      }
      onPointerMove={stroke ? (e) => setStroke({ ...stroke, to: at(e) }) : undefined}
      onPointerUp={
        stroke
          ? (e) => {
              e.stopPropagation();
              setStroke(null);
              finish(stroke.from, at(e));
            }
          : undefined
      }
      onPointerCancel={() => setStroke(null)}
    >
      {gridlines &&
        grids.map(
          (g) =>
            g.plain.length > 0 && (
              <path
                key={g.id}
                className={styles.plain}
                data-testid="table-gridlines"
                transform={`translate(${g.at[0]} ${g.at[1]})`}
                d={g.plain.map(([a, b, c, d]) => `M${a} ${b}L${c} ${d}`).join('')}
                vectorEffect="non-scaling-stroke"
              />
            ),
        )}
      {/* The borders size the first and the last column and row. */}
      {own && grip(own, true, -1)}
      {own && grip(own, false, -1)}
      {own && own.cols.map((_, i) => grip(own, true, i))}
      {own && own.rows.map((_, i) => grip(own, false, i))}
      {line && moved !== null && (
        <path
          className={styles.moving}
          d={line.column ? `M${moved} 0V${slide.height}` : `M0 ${moved}H${slide.width}`}
          vectorEffect="non-scaling-stroke"
        />
      )}
      {tool === 'draw' && stroke && (
        <path
          className={styles.moving}
          data-testid="table-stroke"
          d={
            grids.some((g) => has(g, stroke.from, reach))
              ? `M${stroke.from[0]} ${stroke.from[1]}L${stroke.to[0]} ${stroke.to[1]}`
              : `M${stroke.from[0]} ${stroke.from[1]}H${stroke.to[0]}V${stroke.to[1]}H${stroke.from[0]}z`
          }
          vectorEffect="non-scaling-stroke"
        />
      )}
      {erased && <ErasedEdge {...erased} />}
    </svg>
  );
}

/** The edge the eraser is on. */
function ErasedEdge({
  g,
  edge: { column, index, at },
}: {
  g: SlideTableGrid;
  edge: { column: boolean; index: number; at: number };
}) {
  const [xs, ys] = [edgesOf(g.cols), edgesOf(g.rows)];
  const line = (column ? xs : ys)[index + 1]!;
  const along = column ? ys : xs;
  const [a, b] = [along[at]!, along[at + 1]!];
  return (
    <line
      className={styles.erased}
      transform={`translate(${g.at[0]} ${g.at[1]})`}
      x1={column ? line : a}
      x2={column ? line : b}
      y1={column ? a : line}
      y2={column ? b : line}
      vectorEffect="non-scaling-stroke"
    />
  );
}
