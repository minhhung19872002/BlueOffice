/**
 * Ink replay of BlueDoc and BlueSlide (CORE-INK-001): the page or slide without its ink (engine backdrop), then
 * every stroke drawn again in time order — recorded InkML times (`T`) within a
 * stroke, short pauses between strokes.
 */
import { renderPage, type GlyphStore, type ImageStore } from '@blueoffice/canvas-host';
import type { PageDisplayList, SlideInkObject } from '@blueoffice/platform';
import { useEffect, useMemo, useRef, useState } from 'react';
import styles from './draw.module.css';
import { replayTimeline, visibleAt, type ReplayStroke } from './inkTools';

export interface InkReplayProps {
  /** Without its glyphs and pictures only its size counts: the ink runs over what is below. */
  backdrop: Pick<PageDisplayList, 'width' | 'height'> & Partial<PageDisplayList>;
  objects: SlideInkObject[];
  glyphs?: GlyphStore;
  images?: ImageStore;
  /** Displayed width in CSS pixels. */
  width: number;
  onDone: () => void;
  labels: { region: string; stop: string; again: string; progress: string };
}

/** A rectangle drawn along the points: one path, so that nothing is painted twice. */
function sweep(
  ctx: CanvasRenderingContext2D,
  pts: [number, number, number][],
  [tw, th]: [number, number],
): void {
  ctx.beginPath();
  for (let k = 1; k < pts.length; k++) {
    const [ax, ay, aw] = pts[k - 1]!;
    const [bx, by, bw] = pts[k]!;
    const right = bx >= ax ? 1 : -1;
    const down = by >= ay ? 1 : -1;
    const [ar, ad] = [(right * aw * tw) / 2, (down * aw * th) / 2];
    const [br, bd] = [(right * bw * tw) / 2, (down * bw * th) / 2];
    // The hull of the tip at both ends, always in the same direction of turn.
    const hull: [number, number][] = [
      [ax - ar, ay - ad],
      [ax + ar, ay - ad],
      [bx + br, by - bd],
      [bx + br, by + bd],
      [bx - br, by + bd],
      [ax - ar, ay + ad],
    ];
    if (right * down < 0) hull.reverse();
    hull.forEach(([x, y], i) => (i === 0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y)));
    ctx.closePath();
  }
  ctx.fill();
}

/** Draw the visible part of each stroke (slide points, context already scaled). */
export function drawReplay(
  ctx: CanvasRenderingContext2D,
  strokes: ReplayStroke[],
  counts: number[],
): void {
  strokes.forEach((r, i) => {
    const n = counts[i] ?? 0;
    if (n === 0) return;
    const s = r.stroke;
    const pts = s.points.slice(0, n);
    ctx.save();
    // The opacity of a highlighter is halved for plain paint; multiplied it has all of it.
    ctx.globalAlpha = Math.max(0, Math.min(1, s.highlighter ? 2 * s.opacity : s.opacity));
    if (s.highlighter) ctx.globalCompositeOperation = 'multiply';
    ctx.strokeStyle = `#${s.color}`;
    ctx.fillStyle = `#${s.color}`;
    ctx.lineCap = s.rectTip ? 'square' : 'round';
    ctx.lineJoin = 'round';
    if (pts.length === 1) {
      const p = pts[0]!;
      ctx.beginPath();
      ctx.arc(p[0], p[1], p[2] / 2, 0, Math.PI * 2);
      ctx.fill();
    } else if (s.rectTip && s.tip) {
      sweep(ctx, pts, s.tip);
    } else if (s.opacity < 1 || s.highlighter) {
      // Translucent ink: one path, so overlapping segments do not darken.
      ctx.lineWidth = pts.reduce((a, p) => a + p[2], 0) / pts.length;
      ctx.beginPath();
      ctx.moveTo(pts[0]![0], pts[0]![1]);
      for (const p of pts.slice(1)) ctx.lineTo(p[0], p[1]);
      ctx.stroke();
    } else {
      // Opaque ink: segment by segment, following the pressure width.
      for (let k = 1; k < pts.length; k++) {
        const a = pts[k - 1]!;
        const b = pts[k]!;
        ctx.lineWidth = (a[2] + b[2]) / 2;
        ctx.beginPath();
        ctx.moveTo(a[0], a[1]);
        ctx.lineTo(b[0], b[1]);
        ctx.stroke();
      }
    }
    ctx.restore();
  });
}

export function InkReplay({
  backdrop,
  objects,
  glyphs,
  images,
  width,
  onDone,
  labels,
}: InkReplayProps) {
  const base = useRef<HTMLCanvasElement>(null);
  const top = useRef<HTMLCanvasElement>(null);
  const timeline = useMemo(() => replayTimeline(objects), [objects]);
  const marks = objects.some((o) => o.strokes.some((s) => s.highlighter));
  const [run, setRun] = useState(0);
  const [progress, setProgress] = useState(0);
  const height = backdrop.width > 0 ? Math.round((width * backdrop.height) / backdrop.width) : 0;
  const dpr = typeof window !== 'undefined' ? window.devicePixelRatio || 1 : 1;
  const scale = (width / (backdrop.width || 1)) * dpr;

  // The slide without ink, drawn once.
  useEffect(() => {
    if (!glyphs || !images || !backdrop.commands) return undefined;
    const list = backdrop as PageDisplayList;
    let cancelled = false;
    void (async () => {
      await Promise.all([glyphs.ensure(list), images.ensure(list)]);
      const c = base.current;
      const ctx = c?.getContext('2d');
      if (cancelled || !c || !ctx) return;
      c.width = Math.round(width * dpr);
      c.height = Math.round(height * dpr);
      renderPage(ctx, list, glyphs, scale, images);
    })().catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [backdrop, glyphs, images, width, height, dpr, scale]);

  // The strokes, frame by frame.
  useEffect(() => {
    const c = top.current;
    const ctx = c?.getContext('2d');
    if (!c || !ctx || typeof requestAnimationFrame === 'undefined') return;
    c.width = Math.round(width * dpr);
    c.height = Math.round(height * dpr);
    let raf = 0;
    let t0: number | null = null;
    const frame = (now: number) => {
      t0 ??= now;
      const t = now - t0;
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.clearRect(0, 0, c.width, c.height);
      ctx.setTransform(scale, 0, 0, scale, 0, 0);
      drawReplay(ctx, timeline.strokes, visibleAt(timeline.strokes, t));
      setProgress(timeline.total > 0 ? Math.min(1, t / timeline.total) : 1);
      if (t < timeline.total) raf = requestAnimationFrame(frame);
    };
    raf = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(raf);
  }, [timeline, width, height, dpr, scale, run]);

  useEffect(() => {
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onDone();
    };
    window.addEventListener('keydown', key);
    return () => window.removeEventListener('keydown', key);
  }, [onDone]);

  return (
    <div
      className={`${styles.replay} ${glyphs ? '' : styles.replayOver}`}
      role="region"
      aria-label={labels.region}
      data-testid="ink-replay"
    >
      <canvas ref={base} className={styles.replayCanvas} style={{ width, height }} />
      <canvas
        ref={top}
        className={`${styles.replayCanvas} ${marks && glyphs ? styles.multiply : ''}`}
        style={{ width, height }}
      />
      <div className={styles.replayBar}>
        <progress
          className={styles.replayProgress}
          max={1}
          value={progress}
          aria-label={labels.progress}
        />
        <button type="button" onClick={() => setRun((n) => n + 1)}>
          {labels.again}
        </button>
        <button type="button" onClick={onDone} data-testid="ink-replay-stop">
          {labels.stop}
        </button>
      </div>
    </div>
  );
}
