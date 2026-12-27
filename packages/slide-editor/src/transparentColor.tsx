/**
 * Picture Format › Color › Set Transparent Color: the next press on the picture takes the colour
 * under the pointer away (`a:clrChange`, ECMA-376 Part 1, §20.1.8.16).
 */
import type { PictureFx, SlideCommand, SlideEditResult } from '@blueoffice/platform';
import { useEffect, useRef, useState } from 'react';
import { intoPicture, type Crop } from './cropOverlay';
import styles from './cropOverlay.module.css';

interface Target {
  box: { x: number; y: number; w: number; h: number; rot: number };
  flip: readonly [boolean, boolean];
  crop: Crop;
  fx: PictureFx;
  image: string;
}

/** The part of the picture (0 … 1) under a point given from the middle of its frame. */
export function pointInPicture(
  dx: number,
  dy: number,
  frame: { w: number; h: number; rot: number },
  flip: readonly [boolean, boolean],
  [l, t, r, b]: Crop,
): [number, number] {
  const [x, y] = intoPicture(dx, dy, frame.rot, flip);
  return [l + (x / frame.w + 0.5) * (1 - l - r), t + (y / frame.h + 0.5) * (1 - t - b)];
}

/** The colour (`0xRRGGBB`) of a PNG at (`u`, `v`), parts of its size; `null` outside it. */
async function colorAt(png: string, u: number, v: number): Promise<number | null> {
  if (u < 0 || v < 0 || u >= 1 || v >= 1) return null;
  const image = new Image();
  image.src = `data:image/png;base64,${png}`;
  await image.decode();
  const canvas = document.createElement('canvas');
  canvas.width = 1;
  canvas.height = 1;
  const ctx = canvas.getContext('2d');
  if (!ctx) return null;
  ctx.drawImage(image, -Math.floor(u * image.width), -Math.floor(v * image.height));
  const [r = 0, g = 0, b = 0, a = 0] = ctx.getImageData(0, 0, 1, 1).data;
  return a === 0 ? null : (r << 16) | (g << 8) | b;
}

export function TransparentColorPicker({
  scale,
  run,
  onExit,
  label,
}: {
  /** CSS pixels per point. */
  scale: number;
  run: (cmd: SlideCommand) => Promise<SlideEditResult | null>;
  onExit: () => void;
  label: string;
}) {
  const [target, setTarget] = useState<Target | null>(null);
  const ref = useRef<HTMLDivElement>(null);
  const last = useRef({ run, onExit });
  useEffect(() => {
    last.current = { run, onExit };
  });
  useEffect(() => {
    let live = true;
    void (async () => {
      const { run: ask } = last.current;
      const info = (await ask({ cmd: 'pictureInfo' }))?.picture;
      const raw = await ask({ cmd: 'picturePreviews', presets: [{}], size: 1600 });
      const format = (await ask({ cmd: 'shapeFormat' }))?.shapeFormat;
      const image = raw?.picture?.previews?.[0];
      if (!live) return;
      if (!info || !image || !format) return last.current.onExit();
      setTarget({
        box: format.box,
        flip: format.flip,
        crop: (info.crop ?? [0, 0, 0, 0]).map((v) => v / 100_000) as Crop,
        fx: info.fx,
        image,
      });
    })();
    const away = (e: PointerEvent) => {
      if (!ref.current?.contains(e.target as Node)) last.current.onExit();
    };
    const key = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      e.preventDefault();
      e.stopPropagation();
      last.current.onExit();
    };
    window.addEventListener('pointerdown', away, true);
    window.addEventListener('keydown', key, true);
    return () => {
      live = false;
      window.removeEventListener('pointerdown', away, true);
      window.removeEventListener('keydown', key, true);
    };
  }, []);
  if (!target) return null;
  const { box, flip, crop, fx, image } = target;
  return (
    <div
      ref={ref}
      className={styles.picker}
      role="img"
      aria-label={label}
      data-testid="transparent-color"
      style={{
        left: box.x * scale,
        top: box.y * scale,
        width: box.w * scale,
        height: box.h * scale,
        transform: `rotate(${box.rot}deg)`,
      }}
      onPointerDown={(e) => {
        e.preventDefault();
        e.stopPropagation();
        // The middle of a turned box is that of the box around it.
        const r = e.currentTarget.getBoundingClientRect();
        const [u, v] = pointInPicture(
          e.clientX - (r.left + r.width / 2),
          e.clientY - (r.top + r.height / 2),
          { w: box.w * scale, h: box.h * scale, rot: box.rot },
          flip,
          crop,
        );
        void colorAt(image, u, v)
          .catch(() => null)
          .then((from) => {
            if (from !== null)
              void run({
                cmd: 'pictureFx',
                fx: { ...fx, colorChange: { from, to: from, alpha: 0 } },
              });
            onExit();
          });
      }}
      onClick={(e) => e.stopPropagation()}
    />
  );
}
