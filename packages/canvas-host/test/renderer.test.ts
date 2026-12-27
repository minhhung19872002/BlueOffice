import { describe, expect, it } from 'vitest';
import type { GlyphOutline, PageDisplayList, PathSeg } from '@blueoffice/platform';
import {
  GlyphStore,
  ImageStore,
  missingText,
  renderPage,
  rgba,
  segsToSvg,
  wholePixelRule,
  type CanvasLike,
} from '../src/renderer';

function recorder() {
  const ops: string[] = [];
  const ctx: CanvasLike = {
    fillStyle: '',
    strokeStyle: '',
    lineWidth: 1,
    save: () => ops.push('save'),
    restore: () => ops.push('restore'),
    scale: (x, y) => ops.push(`scale ${x.toFixed(4)} ${y.toFixed(4)}`),
    translate: (x, y) => ops.push(`translate ${x} ${y}`),
    setTransform: (a, _b, _c, d) => ops.push(`setTransform ${a} ${d}`),
    fillRect: (x, y, w, h) => ops.push(`fillRect ${x} ${y} ${w} ${h} ${String(ctx.fillStyle)}`),
    beginPath: () => ops.push('beginPath'),
    moveTo: (x, y) => ops.push(`moveTo ${x} ${y}`),
    lineTo: (x, y) => ops.push(`lineTo ${x} ${y}`),
    rect: (x, y, w, h) => ops.push(`rect ${x} ${y} ${w} ${h}`),
    stroke: (p?: unknown) => ops.push(p ? `stroke ${String(p)}` : 'stroke'),
    clip: (p?: unknown) => ops.push(p ? `clip ${String(p)}` : 'clip'),
    transform: (a, b, c, d, e, f) => ops.push(`transform ${[a, b, c, d, e, f].join(' ')}`),
    createLinearGradient: () => ({
      addColorStop: (o: number, c: string) => ops.push(`stop ${o} ${c}`),
      toString: () => 'gradient',
    }),
    fill: (p) => ops.push(`fill ${String(p)}`),
    setLineDash: (d) => ops.push(`dash ${d.join(',')}`),
    rotate: (a) => ops.push(`rotate ${a.toFixed(3)}`),
    drawImage: (img, sx, sy, sw, sh, dx, dy, dw, dh) =>
      ops.push(`drawImage ${String(img)} ${sx} ${sy} ${sw} ${sh} ${dx} ${dy} ${dw} ${dh}`),
  };
  return { ctx, ops };
}

const page: PageDisplayList = {
  width: 100,
  height: 200,
  commands: [
    {
      op: 'glyphs',
      face: 0,
      size: 10,
      x: 5,
      y: 20,
      color: [255, 0, 0, 255],
      text: 'AB',
      glyphs: [
        [36, 0, 0, 0],
        [37, 6, 0, 1],
      ],
    },
    { op: 'line', x1: 5, y1: 22, x2: 17, y2: 22, width: 0.5, color: [0, 0, 0, 255] },
    { op: 'pushClip', x: 0, y: 0, w: 50, h: 50 },
    { op: 'fillRect', x: 1, y: 2, w: 3, h: 4, color: [0, 0, 255, 128] },
    { op: 'popClip' },
  ],
};

describe('characters no loaded font has', () => {
  const run = (text: string, glyphs: [number, number, number, number][]) =>
    ({
      op: 'glyphs',
      face: 0,
      size: 10,
      x: 5,
      y: 20,
      color: [0, 0, 0, 255],
      text,
      glyphs,
    }) as const;

  it('are found with their text and room', () => {
    // Latin letters, then two Arabic words (two bytes a letter) with a space between.
    const cmd = run('ab \u0645\u0631 \u0628', [
      [36, 0, 0, 0],
      [37, 5, 0, 1],
      [3, 10, 0, 2],
      [0, 13, 0, 3],
      [0, 19, 0, 5],
      [3, 25, 0, 7],
      [0, 28, 0, 8],
    ]);
    expect(missingText({ ...cmd, glyphs: [...cmd.glyphs], color: [0, 0, 0, 255] })).toEqual([
      { from: 3, to: 7, text: '\u0645\u0631 \u0628', x: 13, y: 0 },
    ]);
    const mixed = run('\u0645a', [
      [0, 0, 0, 0],
      [36, 6, 0, 2],
    ]);
    expect(missingText({ ...mixed, glyphs: [...mixed.glyphs], color: [0, 0, 0, 255] })).toEqual([
      { from: 0, to: 1, text: '\u0645', x: 0, y: 0, room: 6 },
    ]);
  });

  it('are drawn by the browser, the others as outlines', async () => {
    const { ctx, ops } = recorder();
    ctx.fillText = (t, x, y, w) => ops.push(`text ${t} ${x} ${y} ${w}`);
    const list: PageDisplayList = {
      width: 100,
      height: 100,
      commands: [
        {
          op: 'glyphs',
          face: 0,
          size: 10,
          x: 5,
          y: 20,
          color: [0, 0, 0, 255],
          text: '\u0645a',
          glyphs: [
            [0, 0, 0, 0],
            [36, 6, 0, 2],
          ],
        },
      ],
    };
    const store = new GlyphStore(
      {
        getGlyphOutlines: async (face, glyphs) =>
          glyphs.map((g) => ({ face, glyph: g, unitsPerEm: 1000, path: `P${g}` })),
      },
      (d) => d,
    );
    await store.ensure(list);
    renderPage(ctx, list, store, 1);
    expect(ops.filter((o) => o.startsWith('text'))).toEqual(['text \u0645 5 20 6']);
    expect(ops.filter((o) => o.startsWith('fill P'))).toEqual(['fill P36']);
  });
});

describe('canvas renderer', () => {
  it('draws rules on whole pixels, their width rounded down', () => {
    const scale = 120 / 72;
    const px = (width: number, at = 100.2) => {
      const r = wholePixelRule({ at, width, from: 10.1, to: 50.3 }, scale, 7, 3);
      return {
        w: r.width * scale,
        edge: (r.at - r.width / 2) * scale + 7,
        from: r.from * scale + 3,
      };
    };
    // Measured on the reference at 120 dpi.
    expect([0.5, 1, 2.25].map((w) => Math.round(px(w).w * 100) / 100)).toEqual([1, 1, 3]);
    for (const w of [0.5, 1, 1.5, 2.25]) {
      const { edge, from } = px(w);
      expect(Math.abs(edge - Math.round(edge))).toBeLessThan(1e-6);
      expect(Math.abs(from - Math.round(from))).toBeLessThan(1e-6);
    }
  });

  it('lets borders and shading meet the pixel edges of the line across them', () => {
    const color: [number, number, number, number] = [0, 0, 0, 255];
    const scale = 120 / 72;
    // Every place of a table row against the pixels: its top line lies below `top`, the next
    // one below `end`.
    for (let top = 30; top < 34; top += 0.17) {
      const end = top + 16.4;
      const list: PageDisplayList = {
        width: 100,
        height: 100,
        commands: [
          { op: 'fillRect', x: 10, y: top, w: 50, h: end - top, color },
          { op: 'line', x1: 10, y1: top + 0.5, x2: 60, y2: top + 0.5, width: 1, color },
          { op: 'line', x1: 10, y1: end + 0.5, x2: 60, y2: end + 0.5, width: 1, color },
          { op: 'line', x1: 10, y1: top, x2: 10, y2: end, width: 1, color },
        ],
      };
      const { ctx, ops } = recorder();
      ctx.getTransform = () => ({ a: scale, b: 0, c: 0, d: scale, e: 0, f: 0 });
      const glyphs = new GlyphStore({ getGlyphOutlines: async () => [] }, (d) => d);
      renderPage(ctx, list, glyphs, scale, undefined, { wholePixels: true });
      const at = (op: string, n: number) =>
        ops.filter((o) => o.startsWith(op)).map((o) => Number(o.split(' ')[n]) * scale);
      // Lines one pixel wide: their upper edge is half a pixel above their centre.
      const [first = 0, second = 0, side = 0] = at('moveTo', 2);
      const [, y = 0, , h = 0] = [1, 2, 3, 4].map((n) => at('fillRect', n)[1] ?? 0);
      expect(side).toBeCloseTo(first - 0.5, 6);
      expect(at('lineTo', 2)[2]).toBeCloseTo(second - 0.5, 6);
      expect(y).toBeCloseTo(first - 0.5, 6);
      expect(y + h).toBeCloseTo(second - 0.5, 6);
    }
  });

  it('moves only straight lines, and only when asked', () => {
    const color: [number, number, number, number] = [0, 0, 0, 255];
    const line = { op: 'line' as const, y1: 10.2, x2: 40, width: 1, color };
    const list: PageDisplayList = {
      width: 50,
      height: 50,
      commands: [
        { ...line, x1: 5, y2: 10.2 },
        { ...line, x1: 5, y2: 20 },
      ],
    };
    const draw = (wholePixels: boolean) => {
      const { ctx, ops } = recorder();
      ctx.getTransform = () => ({ a: 1, b: 0, c: 0, d: 1, e: 0, f: 0 });
      const glyphs = new GlyphStore({ getGlyphOutlines: async () => [] }, (d) => d);
      renderPage(ctx, list, glyphs, 1, undefined, { wholePixels });
      return ops.filter((o) => o.startsWith('moveTo'));
    };
    expect(draw(true)).toEqual(['moveTo 5 10.5', 'moveTo 5 10.2']);
    expect(draw(false)).toEqual(['moveTo 5 10.2', 'moveTo 5 10.2']);
  });

  it('fetches each missing glyph once per face', async () => {
    const requests: number[][] = [];
    const store = new GlyphStore(
      {
        getGlyphOutlines: async (face, glyphs): Promise<GlyphOutline[]> => {
          requests.push(glyphs);
          return glyphs.map((g) => ({
            face,
            glyph: g,
            unitsPerEm: 1000,
            path: g === 37 ? '' : `P${g}`,
          }));
        },
      },
      (d) => `path(${d})`,
    );
    await store.ensure(page);
    await store.ensure(page);
    expect(requests).toEqual([[36, 37]]);
    expect(store.get(0, 36)?.path).toBe('path(P36)');
    expect(store.get(0, 37)?.path).toBeNull();
  });

  it('draws commands in points scaled to device pixels', async () => {
    const store = new GlyphStore(
      {
        getGlyphOutlines: async (face, glyphs) =>
          glyphs.map((g) => ({ face, glyph: g, unitsPerEm: 1000, path: `P${g}` })),
      },
      (d) => d,
    );
    await store.ensure(page);
    const { ctx, ops } = recorder();
    renderPage(ctx, page, store, 2);
    expect(ops[0]).toBe('save');
    expect(ops[1]).toBe('setTransform 2 2');
    expect(ops[2]).toBe('fillRect 0 0 100 200 #ffffff');
    expect(ops).toContain('translate 5 20');
    expect(ops).toContain('scale 0.0100 0.0100');
    expect(ops).toContain('fill P36');
    expect(ops).toContain('translate 11 20');
    expect(ops).toContain('fillRect 1 2 3 4 rgba(0,0,255,0.502)');
    // Clip is balanced.
    expect(ops.filter((o) => o === 'save').length).toBe(ops.filter((o) => o === 'restore').length);
  });

  it('draws pictures (crop, rotation), placeholders and dashed lines', async () => {
    const pic: PageDisplayList = {
      width: 100,
      height: 100,
      commands: [
        {
          op: 'image',
          x: 10,
          y: 10,
          w: 20,
          h: 10,
          image: '/a.png',
          crop: [0.5, 0, 0, 0],
          rotation: 90,
        },
        { op: 'image', x: 0, y: 50, w: 5, h: 5, image: '/b.emf' },
        { op: 'line', x1: 0, y1: 0, x2: 9, y2: 0, width: 1, color: [0, 0, 0, 255], dash: [3, 2] },
      ],
    };
    const fetched: string[] = [];
    const images = new ImageStore(
      {
        getMedia: async (m) => {
          fetched.push(m);
          return m === '/a.png' ? new Uint8Array([1]) : new Uint8Array();
        },
      },
      async () => ({ image: 'IMG', width: 40, height: 20 }),
    );
    await images.ensure(pic);
    await images.ensure(pic);
    expect(fetched).toEqual(['/a.png', '/b.emf']);
    const { ctx, ops } = recorder();
    renderPage(ctx, pic, new GlyphStore({ getGlyphOutlines: async () => [] }), 1, images);
    expect(ops).toContain('translate 20 15');
    expect(ops).toContain('rotate 1.571');
    expect(ops).toContain('drawImage IMG 20 0 20 20 -10 -5 20 10');
    expect(ops).toContain('fillRect -2.5 -2.5 5 5 #e0e0e0');
    expect(ops).toContain('dash 3,2');
    expect(ops).toContain('dash ');
  });

  it('releases decoded pictures when 100 documents are opened and closed (CORE-PERF-001)', async () => {
    // Fake engine + decoder counting live bitmap handles (ImageBitmap.close()).
    let live = 0;
    let peak = 0;
    const decode = async () => {
      live++;
      peak = Math.max(peak, live);
      let open = true;
      const bmp = {
        close: () => {
          if (open) live--;
          open = false;
        },
      };
      return { image: bmp, width: 10, height: 10 };
    };
    const page = (doc: number): PageDisplayList => ({
      width: 100,
      height: 100,
      commands: Array.from({ length: 5 }, (_, k) => ({
        op: 'image' as const,
        image: `/doc${doc}/image${k}.png`,
        x: 0,
        y: 0,
        w: 10,
        h: 10,
      })),
    });
    const images = new ImageStore({ getMedia: async () => new Uint8Array([1]) }, decode);
    for (let doc = 0; doc < 100; doc++) {
      await images.ensure(page(doc));
      expect(images.size).toBe(5);
      // Close (or open the next document) while a decode is still in flight.
      const late = images.ensure(page(doc + 1000));
      images.clear();
      await late;
      expect(images.size).toBe(0);
    }
    expect(live).toBe(0);
    expect(peak).toBeLessThanOrEqual(10);
  });

  it('bounds decoded images without closing bitmaps still being drawn', async () => {
    const closed: string[] = [];
    const images = new ImageStore(
      { getMedia: async (name) => new TextEncoder().encode(name) },
      async (bytes) => {
        const name = new TextDecoder().decode(bytes);
        return { image: { close: () => closed.push(name) }, width: 10, height: 10 };
      },
      400,
      2,
    );
    const page = (name: string): PageDisplayList => ({
      width: 10,
      height: 10,
      commands: [{ op: 'image', image: name, x: 0, y: 0, w: 10, h: 10 }],
    });
    let finish!: () => void;
    let started!: () => void;
    const entered = new Promise<void>((resolve) => {
      started = resolve;
    });
    const held = new Promise<void>((resolve) => {
      finish = resolve;
    });
    const first = images.withPage(page('first'), async () => {
      started();
      await held;
      expect(closed).not.toContain('first');
    });
    await entered;
    await images.withPage(page('second'), () => expect(images.get('second')).toBeDefined());
    expect(closed).toContain('second');
    finish();
    await first;
    expect(images.size).toBe(1);
    images.clear();
    expect(closed).toContain('first');
  });

  it('draws slide paths, gradients, transforms and clip paths', async () => {
    const { ctx, ops } = recorder();
    const glyphs = new GlyphStore({ getGlyphOutlines: async () => [] }, (d) => `P(${d})`);
    const tri: PathSeg[] = [{ M: [0, 0] }, { L: [10, 0] }, { C: [1, 2, 3, 4, 5, 6] }, 'Z'];
    expect(segsToSvg(tri)).toBe('M0 0L10 0C1 2 3 4 5 6Z');
    renderPage(
      ctx,
      {
        width: 10,
        height: 10,
        commands: [
          { op: 'pushTransform', m: [1, 0, 0, 1, 50, 50] },
          { op: 'pushClipPath', segs: [{ M: [0, 0] }, { L: [5, 5] }, 'Z'] },
          {
            op: 'path',
            segs: tri,
            fill: {
              type: 'linear',
              x1: 0,
              y1: 0,
              x2: 10,
              y2: 0,
              stops: [{ offset: 0, color: [255, 0, 0, 255] }],
            },
            stroke: { width: 2, color: [0, 0, 0, 255], dash: [3, 1], cap: 'round', join: 'miter' },
          },
          { op: 'popClip' },
          { op: 'popTransform' },
        ],
      },
      glyphs,
      1,
    );
    expect(ops).toContain('transform 1 0 0 1 50 50');
    expect(ops).toContain('clip P(M0 0L5 5Z)');
    expect(ops).toContain('stop 0 rgba(255,0,0,1.000)');
    expect(ops).toContain('fill P(M0 0L10 0C1 2 3 4 5 6Z)');
    expect(ops).toContain('stroke P(M0 0L10 0C1 2 3 4 5 6Z)');
    expect(ops).toContain('dash 3,1');
    expect(ctx.lineCap).toBe('round');
    // Every push is balanced by a restore.
    expect(ops.filter((o) => o === 'save').length).toBe(ops.filter((o) => o === 'restore').length);
  });

  it('draws blurred shadows and picture opacity', () => {
    const { ctx, ops } = recorder();
    const glyphs = new GlyphStore({ getGlyphOutlines: async () => [] }, (d) => `P(${d})`);
    const c = ctx as typeof ctx & { globalAlpha?: number; filter?: string };
    const seen: (string | number | undefined)[] = [];
    const fill = c.fill.bind(c);
    c.fill = (p: unknown) => {
      seen.push(c.filter, c.globalAlpha);
      fill(p);
    };
    renderPage(
      c,
      {
        width: 10,
        height: 10,
        commands: [
          {
            op: 'blurPath',
            segs: [{ M: [0, 0] }, { L: [5, 5] }, 'Z'],
            color: [0, 0, 0, 128],
            radius: 4,
          },
          { op: 'pushOpacity', alpha: 0.5 },
          {
            op: 'path',
            segs: [{ M: [0, 0] }, 'Z'],
            fill: { type: 'solid', color: [1, 2, 3, 255] },
            stroke: null,
          },
          { op: 'popOpacity' },
        ],
      },
      glyphs,
      2,
    );
    expect(seen[0]).toBe('blur(2px)');
    expect(seen[3]).toBe(0.5);
    expect(ops.filter((o) => o === 'save').length).toBe(ops.filter((o) => o === 'restore').length);
  });

  it('draws a glow as a grown, blurred outline', () => {
    const { ctx } = recorder();
    const glyphs = new GlyphStore({ getGlyphOutlines: async () => [] }, (d) => `P(${d})`);
    const c = ctx as typeof ctx & { filter?: string };
    const strokes: (string | number | undefined)[] = [];
    const stroke = c.stroke.bind(c);
    c.stroke = (p?: unknown) => {
      strokes.push(c.filter, c.lineWidth);
      stroke(p);
    };
    renderPage(
      c,
      {
        width: 10,
        height: 10,
        commands: [
          {
            op: 'blurPath',
            segs: [{ M: [0, 0] }, { L: [5, 5] }, 'Z'],
            color: [255, 192, 0, 160],
            radius: 8,
            spread: 4,
          },
        ],
      },
      glyphs,
      1,
    );
    expect(strokes).toEqual(['blur(4px)', 8]);
  });

  it('draws transparency groups with their blend mode and ignores soft masks', () => {
    const { ctx, ops } = recorder();
    const glyphs = new GlyphStore({ getGlyphOutlines: async () => [] }, (d) => `P(${d})`);
    const c = ctx as typeof ctx & { globalCompositeOperation?: string };
    const seen: (string | undefined)[] = [];
    const fill = c.fill.bind(c);
    c.fill = (p: unknown) => {
      seen.push(c.globalCompositeOperation);
      fill(p);
    };
    const path = {
      op: 'path' as const,
      segs: [{ M: [0, 0] as [number, number] }, 'Z' as const],
      fill: { type: 'solid' as const, color: [1, 2, 3, 255] as [number, number, number, number] },
      stroke: null,
    };
    renderPage(
      c,
      {
        width: 10,
        height: 10,
        commands: [
          { op: 'pushGroup', blend: 'colorDodge' },
          path,
          { op: 'popGroup' },
          {
            op: 'pushGroup',
            mask: { luminosity: true, backdrop: [0, 0, 0, 255], commands: [path] },
          },
          path,
          { op: 'popGroup' },
        ],
      },
      glyphs,
      1,
    );
    expect(seen[0]).toBe('color-dodge');
    expect(seen.length).toBe(2);
    expect(ops.filter((o) => o === 'save').length).toBe(ops.filter((o) => o === 'restore').length);
  });

  it('formats colours', () => {
    expect(rgba([1, 2, 3, 255])).toBe('rgba(1,2,3,1.000)');
  });
});
