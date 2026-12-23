/**
 * Page Layout › Arrange: the draw order of the objects over the cells. Charts, SmartArt and
 * shapes are drawn on the grid's canvas in the order of the engine; slicers and timelines are
 * elements over it, so a frame that is under an object of the canvas leaves that object's box
 * open (which also lets the mouse through).
 */
import type { SheetDrawing, SheetDrawingKind, SheetHost, SheetView } from '@blueoffice/platform';
import { useEffect, useState } from 'react';

interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

/** The commands of Bring Forward ▾ and Send Backward ▾. */
export const ORDER_COMMANDS = {
  'arrange.forward': 'forward',
  'arrange.front': 'front',
  'arrange.backward': 'backward',
  'arrange.back': 'back',
} as const;

/** The commands of Align ▾. */
export const ALIGN_COMMANDS = {
  'arrange.align.left': 'left',
  'arrange.align.center': 'center',
  'arrange.align.right': 'right',
  'arrange.align.top': 'top',
  'arrange.align.middle': 'middle',
  'arrange.align.bottom': 'bottom',
  'arrange.distributeH': 'distributeH',
  'arrange.distributeV': 'distributeV',
} as const;

/** The commands of Rotate ▾. */
export const TURN_COMMANDS: Readonly<Record<string, { by?: number; flip?: [boolean, boolean] }>> = {
  'arrange.rotate.right': { by: 90 },
  'arrange.rotate.left': { by: -90 },
  'arrange.flip.vertical': { flip: [false, true] },
  'arrange.flip.horizontal': { flip: [true, false] },
};

export interface FrameLayer {
  /** Stacking among the frames. */
  z: number;
  /** Boxes of the canvas objects above the frame, in the frame's own coordinates. */
  holes: Box[];
}

export type FrameLayers = ReadonlyMap<string, FrameLayer>;

const isFrame = (kind: SheetDrawingKind) => kind === 'slicer' || kind === 'timeline';

/** The layer of every slicer and timeline (`kind + index`) of `list`, drawn back to front. */
export function frameLayers(
  list: readonly (Pick<SheetDrawing, 'kind' | 'index'> & { box: Box | null })[],
): Map<string, FrameLayer> {
  const out = new Map<string, FrameLayer>();
  list.forEach((f, z) => {
    if (!isFrame(f.kind) || !f.box) return;
    const { x, y, w, h } = f.box;
    const holes = list
      .slice(z + 1)
      .flatMap(({ kind, box: b }) =>
        !isFrame(kind) && b && b.x < x + w && b.x + b.w > x && b.y < y + h && b.y + b.h > y
          ? [{ x: b.x - x, y: b.y - y, w: b.w, h: b.h }]
          : [],
      );
    out.set(`${f.kind}${f.index}`, { z: z + 1, holes });
  });
  return out;
}

/** `clip-path` of a frame of `w` × `h` with `holes`; its handles stick out a little. */
export function clipHoles(w: number, h: number, holes: readonly Box[]): string | undefined {
  if (!holes.length) return undefined;
  const out = 24;
  const rect = (x0: number, y0: number, x1: number, y1: number, back = false) =>
    back ? `M${x0} ${y0}V${y1}H${x1}V${y0}Z` : `M${x0} ${y0}H${x1}V${y1}H${x0}Z`;
  // Holes are drawn the other way round, so overlapping ones stay open.
  const inner = holes.map((b) => rect(b.x, b.y, b.x + b.w, b.y + b.h, true));
  return `path(nonzero, "${rect(-out, -out, w + out, h + out)}${inner.join('')}")`;
}

const NO_LAYERS: FrameLayers = new Map();

/** The layers of the sheet's slicers and timelines (`active`: it has some). */
export function useFrameLayers(
  host: SheetHost | null,
  sheet: number,
  view: SheetView,
  px: (r: Box | null) => Box | null,
  revision: number,
  active: boolean,
): FrameLayers {
  const [layers, setLayers] = useState<FrameLayers>(NO_LAYERS);
  useEffect(() => {
    if (!host || !active) return;
    let cancelled = false;
    void (async () => {
      const list = (await host.exec<SheetDrawing[]>({ cmd: 'drawings', sheet, view })) ?? [];
      const placed = await Promise.all(
        list.map(async ({ kind, index, from, to, rect, hidden }) => ({
          kind,
          index,
          // Pictures and shapes sit between the cells' edges.
          box:
            kind === 'shapeGroup'
              ? hidden
                ? null
                : px(rect ?? null)
              : px(await host.rangeRect(view, from[0], from[1], to[0] - 1, to[1] - 1)),
        })),
      );
      if (!cancelled) setLayers(frameLayers(placed));
    })().catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [host, sheet, view, px, revision, active]);
  return active ? layers : NO_LAYERS;
}
