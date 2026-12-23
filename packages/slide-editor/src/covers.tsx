import type { EngineHost, SlideCover, SlideCoversAnswer } from '@blueoffice/platform';
import { useEffect, useState } from 'react';

const NONE: readonly SlideCover[] = [];

/**
 * What lies over the shapes `ids` of a slide. The editing layer (prompts, dashed outlines, spelling
 * marks) is drawn above the slide; the parts another object hides are masked out of it.
 */
export function useSlideCovers(
  engine: EngineHost,
  /** Changes whenever the deck may have changed. */
  revision: unknown,
  slide: number,
  ids: readonly number[],
): readonly SlideCover[] {
  const [found, setFound] = useState<{ slide: number; list: readonly SlideCover[] }>({
    slide: -1,
    list: NONE,
  });
  const key = [...new Set(ids)].sort((a, b) => a - b).join();
  useEffect(() => {
    if (!key) return;
    let live = true;
    void engine
      .slideCommand({ cmd: 'slideCovers', slide, ids: key.split(',').map(Number) })
      .then((r) => {
        const list = (r as unknown as SlideCoversAnswer).slideCovers ?? NONE;
        if (live)
          setFound((f) =>
            f.slide === slide && JSON.stringify(f.list) === JSON.stringify(list)
              ? f
              : { slide, list },
          );
      })
      .catch(() => {});
    return () => {
      live = false;
    };
  }, [engine, revision, slide, key]);
  return key && found.slide === slide ? found.list : NONE;
}

/** The masks of `covers`, named by `coverMask`. */
export function CoverMasks({
  covers,
  layer,
  width,
  height,
}: {
  covers: readonly SlideCover[];
  layer: string;
  /** Slide size in points. */
  width: number;
  height: number;
}) {
  if (!covers.length) return null;
  // Shapes may lie partly outside the slide.
  const all = { x: -width, y: -height, width: width * 3, height: height * 3 };
  return (
    <defs>
      {covers.map((c) => (
        <mask key={c.id} id={`${layer}-cover-${c.id}`} maskUnits="userSpaceOnUse" {...all}>
          <rect {...all} fill="#fff" />
          <path d={c.d} fill="#000" />
        </mask>
      ))}
    </defs>
  );
}

/** The `mask` attribute for what belongs to shape `id`; undefined when nothing lies over it. */
export function coverMask(
  covers: readonly SlideCover[] | undefined,
  layer: string,
  id: number | null | undefined,
): string | undefined {
  return covers?.some((c) => c.id === id) ? `url(#${layer}-cover-${id})` : undefined;
}

let probe: CanvasRenderingContext2D | null | undefined;

/** Does something lie over slide point (x, y) of shape `id`? */
export function isCovered(
  covers: readonly SlideCover[],
  id: number,
  x: number,
  y: number,
): boolean {
  const c = covers.find((v) => v.id === id);
  if (!c || typeof Path2D === 'undefined') return false;
  probe ??= document.createElement('canvas').getContext('2d');
  return !!probe?.isPointInPath(new Path2D(c.d), x, y);
}
