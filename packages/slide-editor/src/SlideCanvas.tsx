import { GlyphStore, ImageStore, renderPage } from '@blueoffice/canvas-host';
import type { EngineHost } from '@blueoffice/platform';
import { useEffect, useLayoutEffect, useRef } from 'react';
import { canvasFilter, recolor, type ColorMode } from './colorMode';
import { queueDraw, watchNear } from './drawQueue';

export interface SlideCanvasProps {
  engine: EngineHost;
  glyphs: GlyphStore;
  images: ImageStore;
  index: number;
  /** Slide size in points. */
  slide: { width: number; height: number };
  /** Displayed width in CSS pixels. */
  width: number;
  /** Bumped when the presentation changes (forces a redraw). */
  revision?: number;
  className?: string;
  label?: string;
  /** View › Color / Grayscale / Black and White. */
  colorMode?: ColorMode;
  /**
   * One of many (thumbnails, slide sorter): drawn when it comes near the visible part of its
   * list, one after the other, and blank until then.
   */
  lazy?: boolean;
}

/**
 * Shows the backing store 1:1 on the device pixel grid (as BlueDoc's pages): at a fractional display
 * scale the canvas would lie between two pixels and be resampled, which blurs its text. Only a
 * transform: the box in the layout keeps its size. `at` is the shift the canvas has now.
 */
function alignToDevicePixels(
  canvas: HTMLCanvasElement,
  at: { x: number; y: number },
  size: { width: number; height: number },
): void {
  const dpr = window.devicePixelRatio || 1;
  const kx = canvas.width / dpr / size.width;
  const ky = canvas.height / dpr / size.height;
  const box = canvas.getBoundingClientRect();
  // Not drawn at this size yet, or inside something scaled (a transition): left to the browser.
  const plain =
    Math.abs(kx - 1) < 0.02 &&
    Math.abs(ky - 1) < 0.02 &&
    Math.abs(box.width / size.width - 1) < 0.02;
  const left = (box.left - at.x) * dpr;
  const top = (box.top - at.y) * dpr;
  at.x = plain ? (Math.round(left) - left) / dpr : 0;
  at.y = plain ? (Math.round(top) - top) / dpr : 0;
  const css = plain ? `translate(${at.x}px, ${at.y}px) scale(${kx}, ${ky})` : '';
  if (canvas.style.transform !== css) canvas.style.transform = css;
}

/** One slide drawn from its engine display list. */
export function SlideCanvas({
  engine,
  glyphs,
  images,
  index,
  slide,
  width,
  revision = 0,
  className,
  label,
  colorMode = 'color',
  lazy = false,
}: SlideCanvasProps) {
  const ref = useRef<HTMLCanvasElement>(null);
  const shift = useRef({ x: 0, y: 0 });
  const height = slide.width > 0 ? Math.round((width * slide.height) / slide.width) : 0;

  // The canvas shows the slide as it is now.
  const drawn = useRef(false);

  useEffect(() => {
    let cancelled = false;
    const draw = async () => {
      if (cancelled || width <= 0 || height <= 0) return;
      const page = await engine.getPage(index);
      await Promise.all([glyphs.ensure(page), images.ensure(page)]);
      const canvas = ref.current;
      const ctx = canvas?.getContext('2d');
      if (cancelled || !canvas || !ctx) return;
      const dpr = window.devicePixelRatio || 1;
      canvas.width = Math.round(width * dpr);
      canvas.height = Math.round(height * dpr);
      renderPage(ctx, recolor(page, colorMode), glyphs, (width / page.width) * dpr, images);
      alignToDevicePixels(canvas, shift.current, { width, height });
      drawn.current = true;
    };
    drawn.current = false;
    const canvas = ref.current;
    if (!lazy || !canvas) {
      void draw().catch(() => {});
      return () => {
        cancelled = true;
      };
    }
    let drop: (() => void) | undefined;
    const stop = watchNear(canvas, (near) => {
      drop?.();
      drop = undefined;
      if (drawn.current) return;
      if (near) drop = queueDraw(canvas, draw);
      // Out of view: blank rather than what the slide was before.
      else canvas.width = 0;
    });
    return () => {
      cancelled = true;
      stop();
      drop?.();
    };
  }, [engine, glyphs, images, index, width, height, revision, colorMode, lazy]);

  // The stage moves the slide when a pane or the window changes: this renders again then.
  useLayoutEffect(() => {
    if (ref.current && width > 0 && height > 0 && (!lazy || drawn.current)) {
      alignToDevicePixels(ref.current, shift.current, { width, height });
    }
  });

  return (
    <canvas
      ref={ref}
      className={className}
      style={{ width, height, transformOrigin: '0 0', filter: canvasFilter(colorMode) }}
      data-color-mode={colorMode}
      role="img"
      aria-label={label}
    />
  );
}
