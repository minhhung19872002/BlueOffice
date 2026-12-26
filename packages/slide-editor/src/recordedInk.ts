/**
 * Recorded ink in the show (SLIDE-REC-001): while the effect of an ink layer runs, its strokes
 * are drawn again point by point at their recorded times, in place of the finished drawing.
 */
import type { SlideLayerInk } from '@blueoffice/platform';
import { drawReplay } from './draw/InkReplay';
import { REPLAY_SAMPLE_MS, visibleAt, type ReplayStroke } from './draw/inkTools';

/** The strokes with their start and the offsets of their points. */
export function inkTimeline(ink: SlideLayerInk): ReplayStroke[] {
  return ink.strokes.map((stroke) => {
    const t = stroke.times?.length === stroke.points.length ? stroke.times : null;
    const start = t?.[0] ?? 0;
    return {
      stroke,
      start,
      offsets: stroke.points.map((_, i) => (t ? t[i]! - start : i * REPLAY_SAMPLE_MS)),
    };
  });
}

/**
 * Draw `ink` on `canvas` (the slide `width` points wide) from `delay` ms on; the element before
 * the canvas, the finished drawing, is hidden until this is cancelled. `null` where nothing can
 * be drawn frame by frame.
 */
export function playInk(
  canvas: HTMLCanvasElement | null | undefined,
  ink: SlideLayerInk,
  width: number,
  delay: number,
): { cancel: () => void } | null {
  const ctx = canvas?.getContext('2d');
  if (!canvas || !ctx || width <= 0 || typeof requestAnimationFrame !== 'function') return null;
  const strokes = inkTimeline(ink);
  const dpr = window.devicePixelRatio || 1;
  canvas.width = Math.max(1, Math.round(canvas.clientWidth * dpr));
  canvas.height = Math.max(1, Math.round(canvas.clientHeight * dpr));
  const k = canvas.width / width;
  const started = performance.now() + delay;
  const whole = canvas.previousElementSibling as HTMLElement | null;
  if (whole) whole.style.visibility = 'hidden';
  let drawn = -1;
  const clear = () => {
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.clearRect(0, 0, canvas.width, canvas.height);
  };
  const frame = () => {
    const counts = visibleAt(strokes, performance.now() - started);
    const n = counts.reduce((a, b) => a + b, 0);
    if (n !== drawn) {
      drawn = n;
      clear();
      ctx.setTransform(k, 0, 0, k, 0, 0);
      drawReplay(ctx, strokes, counts);
      canvas.dataset.points = String(n);
    }
    // Everything drawn stays until the layer itself is shown.
    raf = requestAnimationFrame(frame);
  };
  let raf = requestAnimationFrame(frame);
  return {
    cancel: () => {
      cancelAnimationFrame(raf);
      clear();
      delete canvas.dataset.points;
      if (whole) whole.style.visibility = '';
    },
  };
}
