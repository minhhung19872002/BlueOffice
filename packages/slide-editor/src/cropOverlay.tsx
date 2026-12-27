/**
 * Cropping on the slide: the whole picture around its frame, with handles on the frame's edges
 * and corners. The frame is `srcRect` (ECMA-376 Part 1, §20.1.8.55): dragging a handle moves
 * that edge, dragging inside moves the picture behind the frame. Leaving applies the crop as one
 * undo step.
 */
import type { SlideBox, SlideCommand, SlideEditResult } from '@blueoffice/platform';
import {
  useEffect,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as ReactPointerEvent,
  type MutableRefObject,
} from 'react';
import styles from './cropOverlay.module.css';

/** Parts cut away: left, top, right, bottom, of the picture. */
export type Crop = [number, number, number, number];

/** What is always left of the picture. */
const LEAST = 0.02;
const STEP = 0.01;
/** Pixels asked of the engine. */
const SIZE = 1024;

const HANDLES = [
  ['nw', 1, 1, 0, 0],
  ['n', 0, 1, 0, 0],
  ['ne', 0, 1, 1, 0],
  ['e', 0, 0, 1, 0],
  ['se', 0, 0, 1, 1],
  ['s', 0, 0, 0, 1],
  ['sw', 1, 0, 0, 1],
  ['w', 1, 0, 0, 0],
] as const;
export type CropHandle = (typeof HANDLES)[number][0];

const between = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** `crop` with a handle dragged by `dx`, `dy` (parts of the whole picture); `move`: the picture. */
export function dragCrop(crop: Crop, handle: CropHandle | 'move', dx: number, dy: number): Crop {
  const [l, t, r, b] = crop;
  if (handle === 'move') {
    const x = between(dx, -r, l);
    const y = between(dy, -b, t);
    return [l - x, t - y, r + x, b + y];
  }
  const sides = HANDLES.find((h) => h[0] === handle);
  if (!sides) return crop;
  const [, left, top, right, bottom] = sides;
  return [
    left ? between(l + dx, 0, 1 - r - LEAST) : l,
    top ? between(t + dy, 0, 1 - b - LEAST) : t,
    right ? between(r - dx, 0, 1 - l - LEAST) : r,
    bottom ? between(b - dy, 0, 1 - t - LEAST) : b,
  ];
}

/** A distance on the screen along the axes of a turned and mirrored picture. */
export function intoPicture(
  dx: number,
  dy: number,
  rot: number,
  flip: readonly [boolean, boolean],
): [number, number] {
  const a = (-rot * Math.PI) / 180;
  const x = dx * Math.cos(a) - dy * Math.sin(a);
  const y = dx * Math.sin(a) + dy * Math.cos(a);
  return [flip[0] ? -x : x, flip[1] ? -y : y];
}

export interface CropOverlayProps {
  /** CSS pixels per point. */
  scale: number;
  run: (cmd: SlideCommand) => Promise<SlideEditResult | null>;
  onExit: () => void;
  /** Ends the cropping from outside (the Crop button), keeping it. */
  leaveRef: MutableRefObject<(() => void) | null>;
  labels: { overlay: string; handle: (h: CropHandle) => string };
}

interface Loaded {
  /** The picture's frame, slide points. */
  frame: SlideBox;
  image: string;
  crop: Crop;
  flip: readonly [boolean, boolean];
}

export function CropOverlay({ scale, run, onExit, leaveRef, labels }: CropOverlayProps) {
  const [loaded, setLoaded] = useState<Loaded | null>(null);
  const [crop, setCrop] = useState<Crop>([0, 0, 0, 0]);
  const root = useRef<HTMLDivElement>(null);
  const drag = useRef<{ x: number; y: number; from: Crop; handle: CropHandle | 'move' } | null>(
    null,
  );
  const last = useRef({ crop, loaded, onExit, run });
  useEffect(() => {
    last.current = { crop, loaded, onExit, run };
  });
  useEffect(() => {
    let live = true;
    void (async () => {
      const { run: ask } = last.current;
      const info = (await ask({ cmd: 'pictureInfo' }))?.picture;
      if (!info) return last.current.onExit();
      const [p, f] = [
        await ask({ cmd: 'picturePreviews', presets: [info.fx], size: SIZE }),
        await ask({ cmd: 'shapeFormat' }),
      ];
      const image = p?.picture?.previews?.[0];
      const format = f?.shapeFormat;
      if (!live) return;
      if (!image || !format) return last.current.onExit();
      // A frame larger than its picture (negative parts) starts at the picture's edge.
      const at = (info.crop ?? [0, 0, 0, 0]).map((v) => Math.max(0, v / 100_000)) as Crop;
      setCrop(at);
      const { x, y, w, h, rot } = format.box;
      const frame = { cx: x + w / 2, cy: y + h / 2, w, h, rot };
      setLoaded({ image, crop: at, flip: format.flip, frame });
    })();
    return () => {
      live = false;
    };
  }, []);

  const leave = useRef(() => {
    const { crop: now, loaded: was, run: send, onExit: exit } = last.current;
    if (was && now.some((v, i) => Math.abs(v - was.crop[i]!) > 1e-5))
      void send({
        cmd: 'pictureCrop',
        crop: now.map((v) => Math.round(v * 100_000)) as Crop,
      });
    exit();
  });
  useEffect(() => {
    leaveRef.current = () => leave.current();
    return () => {
      leaveRef.current = null;
    };
  }, [leaveRef]);
  // A press anywhere else ends the cropping, and keeps it.
  useEffect(() => {
    const down = (e: PointerEvent) => {
      const at = e.target as Element;
      // The Crop button ends it itself.
      if (root.current?.contains(at) || at.closest?.('[data-command^="picture.cropOn"]')) return;
      leave.current();
    };
    document.addEventListener('pointerdown', down, true);
    return () => document.removeEventListener('pointerdown', down, true);
  }, []);
  useEffect(() => {
    if (loaded) root.current?.focus();
  }, [loaded]);

  if (!loaded) return null;
  // The whole picture at the scale it has in its frame.
  const { crop: was, frame } = loaded;
  const whole = {
    w: (frame.w * scale) / Math.max(LEAST, 1 - was[0] - was[2]),
    h: (frame.h * scale) / Math.max(LEAST, 1 - was[1] - was[3]),
  };
  const [flipX, flipY] = loaded.flip;
  /** On the frame; a handle inside it names itself. */
  const start = (e: ReactPointerEvent<HTMLElement>) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    const on = e.target as HTMLElement;
    on.setPointerCapture?.(e.pointerId);
    const handle = (on.dataset.handle as CropHandle | undefined) ?? 'move';
    drag.current = { x: e.clientX, y: e.clientY, from: crop, handle };
  };
  const move = (e: ReactPointerEvent<HTMLElement>) => {
    const d = drag.current;
    if (!d) return;
    const [dx, dy] = intoPicture(e.clientX - d.x, e.clientY - d.y, frame.rot, loaded.flip);
    setCrop(dragCrop(d.from, d.handle, dx / whole.w, dy / whole.h));
  };
  const end = () => {
    drag.current = null;
  };
  const nudge = (handle: CropHandle | 'move') => (e: ReactKeyboardEvent) => {
    const by = { ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] }[
      e.key
    ];
    if (!by) return;
    e.preventDefault();
    e.stopPropagation();
    const [dx, dy] = intoPicture(by[0]! * STEP, by[1]! * STEP, 0, loaded.flip);
    setCrop((c) => dragCrop(c, handle, dx, dy));
  };
  const pct = (v: number) => `${v * 100}%`;
  const inner = {
    left: pct(crop[0]),
    top: pct(crop[1]),
    width: pct(1 - crop[0] - crop[2]),
    height: pct(1 - crop[1] - crop[3]),
  };
  // The picture's corner, so that the frame it had is where it was.
  const left = frame.cx * scale - (frame.w * scale) / 2 - was[flipX ? 2 : 0] * whole.w;
  const top = frame.cy * scale - (frame.h * scale) / 2 - was[flipY ? 3 : 1] * whole.h;
  return (
    <div
      ref={root}
      className={styles.overlay}
      role="group"
      aria-label={labels.overlay}
      tabIndex={-1}
      data-testid="crop-overlay"
      style={{
        left,
        top,
        width: whole.w,
        height: whole.h,
        transformOrigin: `${frame.cx * scale - left}px ${frame.cy * scale - top}px`,
        transform: `rotate(${frame.rot}deg)`,
      }}
      onPointerDown={(e) => e.stopPropagation()}
      onMouseDown={(e) => e.stopPropagation()}
      onClick={(e) => e.stopPropagation()}
      onKeyDown={(e) => {
        if (e.key === 'Escape' || e.key === 'Enter') {
          e.preventDefault();
          leave.current();
        } else nudge('move')(e);
        // The keys of the slide wait until the cropping has ended.
        e.stopPropagation();
      }}
    >
      <div
        className={styles.picture}
        style={{ transform: `scale(${flipX ? -1 : 1}, ${flipY ? -1 : 1})` }}
      >
        <img src={`data:image/png;base64,${loaded.image}`} alt="" draggable={false} />
        <div className={styles.shade} style={{ clipPath: outside(crop) }} />
        <div
          className={styles.frame}
          style={inner}
          onPointerDown={start}
          onPointerMove={move}
          onPointerUp={end}
          onPointerCancel={end}
        >
          {HANDLES.map(([h]) => (
            <button
              key={h}
              type="button"
              className={styles.handle}
              data-handle={h}
              aria-label={labels.handle(h)}
              onKeyDown={nudge(h)}
            />
          ))}
        </div>
      </div>
    </div>
  );
}

/** Everything of the picture but the frame. */
function outside([l, t, r, b]: Crop): string {
  const p = (x: number, y: number) => `${x * 100}% ${y * 100}%`;
  const inner = [p(l, t), p(l, 1 - b), p(1 - r, 1 - b), p(1 - r, t), p(l, t)];
  return `polygon(evenodd, ${[p(0, 0), p(1, 0), p(1, 1), p(0, 1), p(0, 0), ...inner].join(', ')})`;
}
