import type { SlideInkStrokeOut } from '@blueoffice/platform';
import { describe, expect, it } from 'vitest';
import { drawReplay } from '../src/draw/InkReplay';

/** A context that keeps the corners it was given. */
function recorder() {
  const xs: number[] = [];
  const ys: number[] = [];
  const point = (x: number, y: number) => {
    xs.push(x);
    ys.push(y);
  };
  const calls = { fill: 0, stroke: 0 };
  const ctx = {
    globalCompositeOperation: 'source-over',
    globalAlpha: 1,
    save() {},
    restore() {},
    beginPath() {},
    closePath() {},
    arc() {},
    moveTo: point,
    lineTo: point,
    fill: () => calls.fill++,
    stroke: () => calls.stroke++,
  };
  return { ctx, xs, ys, calls };
}

const marker: SlideInkStrokeOut = {
  points: [
    [50, 10, 12],
    [50, 60, 12],
  ],
  color: 'FFE600',
  opacity: 0.5,
  highlighter: true,
  rectTip: true,
  tip: [0.5, 1],
};

describe('ink replay', () => {
  it('draws a highlighter with the width and height of its tip, multiplied', () => {
    const r = recorder();
    drawReplay(
      r.ctx as unknown as CanvasRenderingContext2D,
      [{ stroke: marker, at: [0, 10] } as unknown as Parameters<typeof drawReplay>[1][number]],
      [2],
    );
    expect([Math.min(...r.xs), Math.max(...r.xs)]).toEqual([47, 53]);
    expect([Math.min(...r.ys), Math.max(...r.ys)]).toEqual([4, 66]);
    expect(r.calls).toEqual({ fill: 1, stroke: 0 });
    expect(r.ctx.globalCompositeOperation).toBe('multiply');
    expect(r.ctx.globalAlpha).toBe(1);
  });
});
