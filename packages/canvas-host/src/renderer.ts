import {
  textScale,
  type BlendMode,
  type DisplayCommand,
  type EngineHost,
  type PageDisplayList,
  type Paint,
  type PathSeg,
  type Rgba,
} from '@blueoffice/platform';

/** CSS pixels per point at 100 % zoom (96 dpi screen). */
const PX_PER_PT = 96 / 72;

/** CSS pixels per point of a document at 100 %: 1/72 inch on screen at any text size. */
export const pxPerPt = (): number => PX_PER_PT / textScale();

/** The subset of CanvasRenderingContext2D the renderer needs (mockable in tests). */
export interface CanvasLike {
  save(): void;
  restore(): void;
  scale(x: number, y: number): void;
  translate(x: number, y: number): void;
  setTransform(a: number, b: number, c: number, d: number, e: number, f: number): void;
  fillRect(x: number, y: number, w: number, h: number): void;
  beginPath(): void;
  moveTo(x: number, y: number): void;
  lineTo(x: number, y: number): void;
  rect(x: number, y: number, w: number, h: number): void;
  /** Without argument: the current path; with a Path2D: that path. */
  stroke(path?: unknown): void;
  clip(path?: unknown): void;
  fill(path: unknown): void;
  fillStyle: unknown;
  strokeStyle: unknown;
  lineWidth: number;
  setLineDash?(segments: number[]): void;
  rotate?(angle: number): void;
  /** Multiply the current transform (slides: shape/group transforms). */
  transform?(a: number, b: number, c: number, d: number, e: number, f: number): void;
  createLinearGradient?(x0: number, y0: number, x1: number, y1: number): GradientLike;
  createRadialGradient?(
    x0: number,
    y0: number,
    r0: number,
    x1: number,
    y1: number,
    r1: number,
  ): GradientLike;
  lineCap?: string;
  lineJoin?: string;
  /** Group opacity (pictures with alphaModFix). */
  globalAlpha?: number;
  /** Blend mode of transparency groups (PDF pages). */
  globalCompositeOperation?: string;
  /** CSS filter (blurred shadows). */
  filter?: string;
  getTransform?(): { a: number; b: number; c?: number; d?: number; e?: number; f?: number };
  /** Repeating image fill (screen shading patterns). */
  createPattern?(image: unknown, repetition: string): PatternLike | null;
  drawImage?(
    img: unknown,
    sx: number,
    sy: number,
    sw: number,
    sh: number,
    dx: number,
    dy: number,
    dw: number,
    dh: number,
  ): void;
  /** Text in the browser's own fonts, for characters no loaded font has. */
  font?: string;
  fillText?(text: string, x: number, y: number, maxWidth?: number): void;
}

/** A canvas pattern (`setTransform` anchors its tiles). */
export interface PatternLike {
  setTransform?(m: { a: number; b: number; c: number; d: number; e: number; f: number }): void;
}

/** 8 × 8 tiles of shading patterns by tile bits and colours. */
const patternTiles = new Map<string, unknown>();

/** A pixel of a slide's pattern in points (`bo_render::PAPER_PIXEL`). */
const PAPER_PIXEL = 0.75;

/** The tile of a `fillPattern` (bit 7 of a row = left column, set bits `fg`), or `null`
 * where no offscreen canvas exists (the mixed colour of the preceding `fillRect` stays). */
function patternTile(tile: number[], fg: Rgba, bg: Rgba): unknown {
  const key = `${tile.join(',')}|${fg.join(',')}|${bg.join(',')}`;
  const hit = patternTiles.get(key);
  if (hit) return hit;
  if (typeof OffscreenCanvas === 'undefined') return null;
  const canvas = new OffscreenCanvas(8, 8);
  const c = canvas.getContext('2d');
  if (!c) return null;
  const img = c.createImageData(8, 8);
  for (let y = 0; y < 8; y++) {
    for (let x = 0; x < 8; x++) {
      const on = ((tile[y] ?? 0) >> (7 - x)) & 1;
      const col = on ? fg : bg;
      const i = (y * 8 + x) * 4;
      img.data[i] = col[0];
      img.data[i + 1] = col[1];
      img.data[i + 2] = col[2];
      img.data[i + 3] = col[3];
    }
  }
  c.putImageData(img, 0, 0);
  patternTiles.set(key, canvas);
  return canvas;
}

/** A decoded picture. */
export interface LoadedImage {
  image: unknown;
  width: number;
  height: number;
}

export type ImageDecoder = (bytes: Uint8Array) => Promise<LoadedImage | null>;

const defaultDecoder: ImageDecoder = async (bytes) => {
  if (typeof createImageBitmap === 'undefined') return null;
  try {
    const bmp = await createImageBitmap(new Blob([bytes as BlobPart]));
    return { image: bmp, width: bmp.width, height: bmp.height };
  } catch {
    return null; // unsupported format (EMF/WMF…): placeholder box
  }
};

/** Caches pictures referenced by `image` commands (bytes fetched from the engine). */
export class ImageStore {
  private images = new Map<string, LoadedImage | null>();
  private pins = new Map<string, number>();
  /** Bumped by `clear`: decodes started for an earlier document are dropped. */
  private generation = 0;

  constructor(
    private readonly engine: Pick<EngineHost, 'getMedia'>,
    private readonly decode: ImageDecoder = defaultDecoder,
    private readonly maxBytes = 64 * 1024 * 1024,
    private readonly maxEntries = 256,
  ) {}

  get(media: string): LoadedImage | null | undefined {
    const value = this.images.get(media);
    if (this.images.has(media)) {
      this.images.delete(media);
      this.images.set(media, value ?? null);
    }
    return value;
  }

  /** Keep page images alive while they are fetched and drawn, then evict old bitmaps. */
  async withPage<T>(page: PageDisplayList, draw: () => Promise<T> | T): Promise<T> {
    const names = new Set(page.commands.flatMap((c) => (c.op === 'image' ? [c.image] : [])));
    const generation = this.generation;
    for (const name of names) this.pins.set(name, (this.pins.get(name) ?? 0) + 1);
    try {
      await this.ensure(page);
      return await draw();
    } finally {
      if (generation === this.generation) {
        for (const name of names) {
          const count = this.pins.get(name) ?? 0;
          if (count <= 1) this.pins.delete(name);
          else this.pins.set(name, count - 1);
        }
        this.trim();
      }
    }
  }

  private trim(): void {
    let bytes = 0;
    for (const image of this.images.values()) if (image) bytes += image.width * image.height * 4;
    for (const [name, image] of this.images) {
      if (bytes <= this.maxBytes && this.images.size <= this.maxEntries) break;
      if (this.pins.has(name)) continue;
      if (image) bytes -= image.width * image.height * 4;
      release(image);
      this.images.delete(name);
    }
  }

  /** Number of decoded pictures held (tests, CORE-PERF-001). */
  get size(): number {
    return this.images.size;
  }

  /**
   * Forget everything (new document, view closed). Decoded `ImageBitmap`s are closed so
   * their pixel memory is released now rather than whenever the GC runs.
   */
  clear(): void {
    this.generation++;
    this.pins.clear();
    for (const img of this.images.values()) release(img);
    this.images.clear();
  }

  async ensure(page: PageDisplayList): Promise<void> {
    const missing = new Set<string>();
    for (const c of page.commands) {
      if (c.op === 'image' && !this.images.has(c.image)) missing.add(c.image);
    }
    const gen = this.generation;
    await Promise.all(
      [...missing].map(async (m) => {
        const bytes = await this.engine.getMedia(m);
        const img = bytes.length ? await this.decode(bytes) : null;
        // Cleared meanwhile (another document) or decoded twice: keep nothing stale.
        if (gen !== this.generation || this.images.has(m)) release(img);
        else this.images.set(m, img);
      }),
    );
  }
}

/** Close a decoded picture that has a `close()` (ImageBitmap). */
function release(img: LoadedImage | null | undefined): void {
  const bmp = img?.image as { close?: () => void } | null | undefined;
  if (bmp && typeof bmp.close === 'function') bmp.close();
}

export type PathFactory = (svgPath: string) => unknown;

export interface GradientLike {
  addColorStop(offset: number, color: string): void;
}

/** `bo_render::PathSeg` list → SVG path data. */
export function segsToSvg(segs: PathSeg[]): string {
  const out: string[] = [];
  for (const s of segs) {
    if (s === 'Z') out.push('Z');
    else if ('M' in s) out.push(`M${s.M[0]} ${s.M[1]}`);
    else if ('L' in s) out.push(`L${s.L[0]} ${s.L[1]}`);
    else if ('Q' in s) out.push(`Q${s.Q.join(' ')}`);
    else out.push(`C${s.C.join(' ')}`);
  }
  return out.join('');
}

const defaultPathFactory: PathFactory = (d) => new Path2D(d);

export const rgba = (c: Rgba): string => `rgba(${c[0]},${c[1]},${c[2]},${(c[3] / 255).toFixed(3)})`;

interface CachedGlyph {
  path: unknown | null;
  unitsPerEm: number;
}

/** Caches glyph outlines fetched from the engine as Path2D objects. */
export class GlyphStore {
  private glyphs = new Map<string, CachedGlyph>();

  constructor(
    private readonly engine: Pick<EngineHost, 'getGlyphOutlines'>,
    private readonly makePath: PathFactory = defaultPathFactory,
  ) {}

  get size(): number {
    return this.glyphs.size;
  }

  /** Builds a path object from SVG path data (shared with shape drawing). */
  path(d: string): unknown {
    return this.makePath(d);
  }

  get(face: number, glyph: number): CachedGlyph | undefined {
    return this.glyphs.get(`${face}:${glyph}`);
  }

  /** Fetch every outline used by `page` that is not cached yet (one request per face). */
  async ensure(page: PageDisplayList): Promise<void> {
    const missing = new Map<number, Set<number>>();
    for (const c of page.commands) {
      if (c.op !== 'glyphs') continue;
      for (const g of c.glyphs) {
        if (!this.glyphs.has(`${c.face}:${g[0]}`)) {
          let s = missing.get(c.face);
          if (!s) missing.set(c.face, (s = new Set()));
          s.add(g[0]);
        }
      }
    }
    await Promise.all(
      [...missing].map(async ([face, ids]) => {
        const outlines = await this.engine.getGlyphOutlines(face, [...ids]);
        for (const o of outlines) {
          this.glyphs.set(`${o.face}:${o.glyph}`, {
            path: o.path ? this.makePath(o.path) : null,
            unitsPerEm: o.unitsPerEm,
          });
        }
      }),
    );
  }
}

/** How a page is drawn: on paper or see-through, and which part of it. */
export interface RenderPageOptions {
  /** Leave the background see-through (a layer over other layers). */
  transparent?: boolean;
  /** Page point drawn at the canvas origin (a canvas holding only a part of the page). */
  origin?: [number, number];
  /** Horizontal and vertical lines and boxes cover whole device pixels (a page on screen). */
  wholePixels?: boolean;
}

/** A line across one axis: `at` its centre, `width` and the ends `from` / `to` along it. */
interface Rule {
  at: number;
  width: number;
  from: number;
  to: number;
}

/**
 * The rule on whole device pixels, as desktop word processors draw it (measured at 120 dpi:
 * ½ pt and 1 pt lines are 1 pixel wide, 2¼ pt lines 3): the width rounded down, at least one
 * pixel. `across` / `along` = the device offset of point 0 on each axis.
 */
export function wholePixelRule(r: Rule, scale: number, across: number, along: number): Rule {
  const width = Math.max(1, Math.floor(r.width * scale + 0.01));
  // Odd widths centre on a pixel centre, even ones on a pixel edge.
  const half = width % 2 ? 0.5 : 0;
  const snap = (v: number, offset: number, shift: number) =>
    (Math.round(v * scale + offset - shift) + shift - offset) / scale;
  return {
    at: snap(r.at, across, half),
    width: width / scale,
    from: snap(r.from, along, 0),
    to: snap(r.to, along, 0),
  };
}

/** Where the edges of the horizontal lines of a page lie on screen: exact edge → drawn edge. */
type RuleEdges = Map<number, number>;

/** Key of a height in {@link RuleEdges}: a twentieth of a point. */
const edgeKey = (y: number) => Math.round(y * 20);

/**
 * The edges of the page's own horizontal lines. A vertical border starts at the exact edge of the
 * one across it and a shading ends there: with the line's width rounded down, both must follow
 * the edge it is drawn with, or they stand out by a pixel.
 */
function ruleEdges(commands: DisplayCommand[], scale: number, offset: number): RuleEdges {
  const edges: RuleEdges = new Map();
  let depth = 0;
  for (const c of commands) {
    if (c.op === 'pushTransform') depth++;
    else if (c.op === 'popTransform') depth--;
    else if (c.op === 'line' && depth === 0 && c.y1 === c.y2) {
      const r = wholePixelRule({ at: c.y1, width: c.width, from: 0, to: 0 }, scale, offset, 0);
      for (const side of [-0.5, 0.5]) {
        edges.set(edgeKey(c.y1 + side * c.width), r.at + side * r.width);
      }
    }
  }
  return edges;
}

/** `cmd` with a horizontal or vertical line or a filled box on whole pixels, else as it is. */
function onPixels(
  cmd: DisplayCommand,
  m: ReturnType<NonNullable<CanvasLike['getTransform']>>,
  edges: RuleEdges | null,
): DisplayCommand {
  if ((m.b ?? 0) !== 0 || (m.c ?? 0) !== 0 || m.a <= 0 || (m.d ?? m.a) !== m.a) return cmd;
  const [e, f] = [m.e ?? 0, m.f ?? 0];
  const round = (v: number, offset: number) => (Math.round(v * m.a + offset) - offset) / m.a;
  const height = (y: number) => edges?.get(edgeKey(y)) ?? round(y, f);
  if (cmd.op === 'fillRect') {
    const [x, y] = [round(cmd.x, e), height(cmd.y)];
    const w = Math.max(round(cmd.x + cmd.w, e) - x, 1 / m.a);
    return { ...cmd, x, y, w, h: Math.max(height(cmd.y + cmd.h) - y, 1 / m.a) };
  }
  if (cmd.op !== 'line') return cmd;
  if (cmd.y1 === cmd.y2) {
    const r = { at: cmd.y1, width: cmd.width, from: cmd.x1, to: cmd.x2 };
    const s = wholePixelRule(r, m.a, f, e);
    return { ...cmd, x1: s.from, x2: s.to, y1: s.at, y2: s.at, width: s.width };
  }
  if (cmd.x1 === cmd.x2) {
    const r = { at: cmd.x1, width: cmd.width, from: cmd.y1, to: cmd.y2 };
    const s = wholePixelRule(r, m.a, e, f);
    return { ...cmd, y1: height(cmd.y1), y2: height(cmd.y2), x1: s.at, x2: s.at, width: s.width };
  }
  return cmd;
}

/**
 * Draw a page display list. `scale` = device pixels per point.
 * The page background is painted white first (documents are always on paper),
 * unless `opts.transparent`.
 */
export function renderPage(
  ctx: CanvasLike,
  page: PageDisplayList,
  glyphs: GlyphStore,
  scale: number,
  images?: ImageStore,
  opts: RenderPageOptions = {},
): void {
  ctx.save();
  const [ox, oy] = opts.origin ?? [0, 0];
  ctx.setTransform(scale, 0, 0, scale, -ox * scale, -oy * scale);
  if (!opts.transparent) {
    ctx.fillStyle = '#ffffff';
    ctx.fillRect(0, 0, page.width, page.height);
  }
  const edges = opts.wholePixels ? ruleEdges(page.commands, scale, -oy * scale) : null;
  let depth = 0;
  for (const cmd of page.commands) {
    if (cmd.op === 'pushTransform') depth++;
    else if (cmd.op === 'popTransform') depth--;
    const snaps = edges && (cmd.op === 'line' || cmd.op === 'fillRect');
    const m = snaps ? ctx.getTransform?.() : undefined;
    drawCommand(ctx, m ? onPixels(cmd, m, depth ? null : edges) : cmd, glyphs, images);
  }
  ctx.restore();
}

/** A stretch of a run without glyphs (glyph 0) in the fonts of the engine. */
interface MissingText {
  /** Glyphs `from` ≤ i < `to`. */
  from: number;
  to: number;
  text: string;
  x: number;
  y: number;
  /** Space up to the next glyph; `undefined` at the end of the run. */
  room?: number;
}

/**
 * The characters of a run that no loaded font has: the browser build has the bundled fonts
 * only, without Arabic, Thai, Chinese, … The browser's own fonts draw them.
 */
export function missingText(cmd: Extract<DisplayCommand, { op: 'glyphs' }>): MissingText[] {
  const out: MissingText[] = [];
  const gs = cmd.glyphs;
  if (!gs.some((g) => g[0] === 0)) return out;
  const bytes = new TextEncoder().encode(cmd.text);
  const slice = (a: number, b: number) => new TextDecoder().decode(bytes.subarray(a, b));
  const starts = [...new Set(gs.map((g) => g[3]))].sort((a, b) => a - b);
  const after = (cluster: number) => starts.find((c) => c > cluster) ?? bytes.length;
  const blank = (i: number) => slice(gs[i]![3], after(gs[i]![3])).trim() === '';
  for (let i = 0; i < gs.length; i++) {
    if (gs[i]![0] !== 0) continue;
    // Words apart by spaces only stay together: the browser orders them.
    let to = i + 1;
    for (let k = to; k < gs.length && (gs[k]![0] === 0 || blank(k)); k++)
      if (gs[k]![0] === 0) to = k + 1;
    const own = gs.slice(i, to).map((g) => g[3]);
    const text = slice(Math.min(...own), after(Math.max(...own)));
    const next = gs[to];
    out.push({
      from: i,
      to,
      text,
      x: gs[i]![1],
      y: gs[i]![2],
      ...(next && next[1] > gs[i]![1] ? { room: next[1] - gs[i]![1] } : {}),
    });
    i = to - 1;
  }
  return out;
}

function drawCommand(
  ctx: CanvasLike,
  cmd: DisplayCommand,
  glyphs: GlyphStore,
  images?: ImageStore,
): void {
  switch (cmd.op) {
    case 'fillRect':
      ctx.fillStyle = rgba(cmd.color);
      ctx.fillRect(cmd.x, cmd.y, cmd.w, cmd.h);
      break;
    case 'fillPattern': {
      // ECMA-376 Part 1, §17.18.78 on screen: 8 × 8 device-pixel tiles anchored at the
      // page's top-left device pixel, over the mixed colour of the preceding fillRect
      // (kept where patterns cannot be drawn).
      const m = ctx.getTransform?.();
      const tile = patternTile(cmd.tile, cmd.fg, cmd.bg);
      const pattern = tile && ctx.createPattern ? ctx.createPattern(tile, 'repeat') : null;
      if (!m || !pattern || (m.c ?? 0) !== 0 || (m.b ?? 0) !== 0) break;
      const d = m.d ?? m.a;
      const e = m.e ?? 0;
      const f = m.f ?? 0;
      const x0 = Math.round(m.a * cmd.x + e);
      const y0 = Math.round(d * cmd.y + f);
      const x1 = Math.round(m.a * (cmd.x + cmd.w) + e);
      const y1 = Math.round(d * (cmd.y + cmd.h) + f);
      // §20.1.8.47: the pattern of a slide grows with it.
      const kx = cmd.paper ? m.a * PAPER_PIXEL : 1;
      const ky = cmd.paper ? d * PAPER_PIXEL : 1;
      pattern.setTransform?.({ a: kx, b: 0, c: 0, d: ky, e: Math.round(e), f: Math.round(f) });
      ctx.save();
      ctx.setTransform(1, 0, 0, 1, 0, 0);
      ctx.fillStyle = pattern;
      ctx.fillRect(x0, y0, x1 - x0, y1 - y0);
      ctx.restore();
      break;
    }
    case 'line':
      ctx.strokeStyle = rgba(cmd.color);
      ctx.lineWidth = cmd.width;
      ctx.beginPath();
      ctx.moveTo(cmd.x1, cmd.y1);
      ctx.lineTo(cmd.x2, cmd.y2);
      if (cmd.dash) ctx.setLineDash?.(cmd.dash);
      ctx.stroke();
      if (cmd.dash) ctx.setLineDash?.([]);
      break;
    case 'image': {
      const img = images?.get(cmd.image);
      ctx.save();
      ctx.translate(cmd.x + cmd.w / 2, cmd.y + cmd.h / 2);
      if (cmd.rotation) ctx.rotate?.((cmd.rotation * Math.PI) / 180);
      if (img && ctx.drawImage) {
        const [l, t, r, b] = cmd.crop ?? [0, 0, 0, 0];
        const sw = img.width * Math.max(0.0001, 1 - l - r);
        const sh = img.height * Math.max(0.0001, 1 - t - b);
        ctx.drawImage(
          img.image,
          img.width * l,
          img.height * t,
          sw,
          sh,
          -cmd.w / 2,
          -cmd.h / 2,
          cmd.w,
          cmd.h,
        );
      } else {
        ctx.fillStyle = '#e0e0e0';
        ctx.fillRect(-cmd.w / 2, -cmd.h / 2, cmd.w, cmd.h);
      }
      ctx.restore();
      break;
    }
    case 'glyphs': {
      ctx.fillStyle = rgba(cmd.color);
      const missing = ctx.fillText ? missingText(cmd) : [];
      for (const m of missing) {
        ctx.save();
        ctx.font = `${cmd.size}px "Segoe UI", "Noto Sans", system-ui, sans-serif`;
        ctx.fillText!(m.text, cmd.x + m.x, cmd.y + m.y, m.room);
        ctx.restore();
      }
      for (const [i, g] of cmd.glyphs.entries()) {
        if (missing.some((m) => i >= m.from && i < m.to)) continue;
        const cached = glyphs.get(cmd.face, g[0]);
        if (!cached?.path) continue;
        const s = cmd.size / cached.unitsPerEm;
        ctx.save();
        ctx.translate(cmd.x + g[1], cmd.y + g[2]);
        ctx.scale(s, s);
        ctx.fill(cached.path);
        ctx.restore();
      }
      break;
    }
    case 'pushClip':
      ctx.save();
      ctx.beginPath();
      ctx.rect(cmd.x, cmd.y, cmd.w, cmd.h);
      ctx.clip();
      break;
    case 'popClip':
      ctx.restore();
      break;
    case 'path': {
      const path = glyphs.path(segsToSvg(cmd.segs));
      if (cmd.fill) {
        ctx.fillStyle = paintStyle(ctx, cmd.fill);
        ctx.fill(path);
      }
      if (cmd.stroke && cmd.stroke.width > 0) {
        ctx.strokeStyle = rgba(cmd.stroke.color);
        ctx.lineWidth = cmd.stroke.width;
        ctx.lineCap = cmd.stroke.cap;
        ctx.lineJoin = cmd.stroke.join;
        ctx.setLineDash?.(cmd.stroke.dash);
        ctx.stroke(path);
        ctx.setLineDash?.([]);
      }
      break;
    }
    case 'pushTransform':
      ctx.save();
      ctx.transform?.(...cmd.m);
      break;
    case 'popTransform':
      ctx.restore();
      break;
    case 'pushClipPath':
      ctx.save();
      ctx.clip(glyphs.path(segsToSvg(cmd.segs)));
      break;
    case 'pushOpacity':
      ctx.save();
      ctx.globalAlpha = (ctx.globalAlpha ?? 1) * cmd.alpha;
      break;
    case 'popOpacity':
      ctx.restore();
      break;
    case 'pushGroup':
      // Transparency group: the blend mode maps onto the canvas composite operation of
      // the group's content (each draw blends with what is below, close to the group
      // result for non-overlapping content); the soft mask is not applied on canvas,
      // the group is drawn as plain content (see `bo_render::Command::PushGroup`).
      ctx.save();
      if (cmd.blend) ctx.globalCompositeOperation = COMPOSITE[cmd.blend];
      break;
    case 'popGroup':
      ctx.restore();
      break;
    case 'blurPath': {
      // Canvas filter blur (CSS px of the device): radius points × current scale.
      ctx.save();
      const m = ctx.getTransform?.() ?? { a: 1, b: 0 };
      const scale = Math.hypot(m.a, m.b);
      ctx.filter = `blur(${(cmd.radius * scale) / 2}px)`;
      ctx.fillStyle = rgba(cmd.color);
      const path = glyphs.path(segsToSvg(cmd.segs));
      ctx.fill(path);
      if (cmd.spread) {
        // Glow (§20.1.8.32): the outline grown by `spread` before the blur.
        ctx.strokeStyle = rgba(cmd.color);
        ctx.lineWidth = cmd.spread * 2;
        ctx.lineJoin = 'round';
        ctx.stroke(path);
      }
      ctx.restore();
      break;
    }
  }
}

/** Canvas composite operation of each PDF blend mode (same formulas, W3C Compositing §10). */
const COMPOSITE: Record<BlendMode, string> = {
  multiply: 'multiply',
  screen: 'screen',
  overlay: 'overlay',
  darken: 'darken',
  lighten: 'lighten',
  colorDodge: 'color-dodge',
  colorBurn: 'color-burn',
  hardLight: 'hard-light',
  softLight: 'soft-light',
  difference: 'difference',
  exclusion: 'exclusion',
  hue: 'hue',
  saturation: 'saturation',
  color: 'color',
  luminosity: 'luminosity',
};

function paintStyle(ctx: CanvasLike, p: Paint): unknown {
  if (p.type === 'solid') return rgba(p.color);
  const g =
    p.type === 'linear'
      ? ctx.createLinearGradient?.(p.x1, p.y1, p.x2, p.y2)
      : ctx.createRadialGradient?.(p.cx, p.cy, 0, p.cx, p.cy, p.r);
  if (!g) return rgba(p.stops[0]?.color ?? [0, 0, 0, 255]);
  for (const s of p.stops) g.addColorStop(Math.min(1, Math.max(0, s.offset)), rgba(s.color));
  return g;
}
