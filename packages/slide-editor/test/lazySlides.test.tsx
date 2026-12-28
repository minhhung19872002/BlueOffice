// @vitest-environment happy-dom
import { act, cleanup, render } from '@testing-library/react';
import { GlyphStore, ImageStore } from '@blueoffice/canvas-host';
import type { EngineHost } from '@blueoffice/platform';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { SlideCanvas } from '../src/SlideCanvas';

/** Tells what is near the visible part only when the test says so. */
class Observer {
  static all: Observer[] = [];
  seen = new Set<Element>();
  constructor(readonly tell: (e: Partial<IntersectionObserverEntry>[]) => void) {
    Observer.all.push(this);
  }
  observe(el: Element) {
    this.seen.add(el);
  }
  unobserve(el: Element) {
    this.seen.delete(el);
  }
}

const pages: number[] = [];
const engine = {
  getPage: (i: number) => {
    pages.push(i);
    return Promise.resolve({ width: 960, height: 540, commands: [] });
  },
  getGlyphOutlines: () => Promise.resolve([]),
} as unknown as EngineHost;
const glyphs = new GlyphStore(engine, () => ({}));
const images = new ImageStore(engine as never);
const slide = { width: 960, height: 540 };

const list = (revision: number, lazy = true) => (
  <nav style={{ overflowY: 'auto' }}>
    {[0, 1, 2].map((i) => (
      <SlideCanvas
        key={i}
        {...{ engine, glyphs, images, slide, revision, lazy }}
        index={i}
        width={160}
        label={`slide ${i + 1}`}
      />
    ))}
  </nav>
);

const near = async (at: Record<number, boolean>, all: HTMLCanvasElement[]) => {
  await act(async () => {
    for (const o of Observer.all) {
      const entries = Object.entries(at)
        .map(([i, isIntersecting]) => ({ target: all[Number(i)]!, isIntersecting }))
        .filter((e) => o.seen.has(e.target));
      if (entries.length) o.tell(entries);
    }
    await new Promise((r) => setTimeout(r, 60));
  });
};

beforeEach(() => {
  pages.length = 0;
  Observer.all = [];
  vi.stubGlobal('IntersectionObserver', Observer);
  const ctx = new Proxy({}, { get: () => () => undefined, set: () => true });
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(ctx as never);
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

it('draws slides when they come near the visible part, others stay blank', async () => {
  const view = render(list(1));
  const all = [...view.container.querySelectorAll('canvas')];
  await near({ 0: true, 1: false, 2: false }, all);
  expect(pages).toEqual([0]);
  expect(all[0]!.width).toBe(160);
  expect(all[1]!.width).toBe(0);
  // Blank, but as large as the slide and known by name.
  expect(all[1]!.style.width).toBe('160px');
  expect(all[1]!.getAttribute('aria-label')).toBe('slide 2');
  await near({ 1: true }, all);
  expect(pages).toEqual([0, 1]);
  // Seen again without a change: as it is.
  await near({ 0: false }, all);
  await near({ 0: true }, all);
  expect(pages).toEqual([0, 1]);
  expect(all[0]!.width).toBe(160);
});

it('a slide changed out of view is blank and drawn when it comes into view', async () => {
  const view = render(list(1));
  const all = [...view.container.querySelectorAll('canvas')];
  await near({ 0: true, 1: true, 2: true }, all);
  expect([...pages].sort()).toEqual([0, 1, 2]);
  pages.length = 0;
  view.rerender(list(2));
  await near({ 0: true, 1: true, 2: false }, all);
  expect([...pages].sort()).toEqual([0, 1]);
  expect(all[2]!.width).toBe(0);
  await near({ 2: true }, all);
  expect(pages).toContain(2);
  expect(all[2]!.width).toBe(160);
});

it('a slide that left the visible part before its turn is not drawn', async () => {
  const view = render(list(1));
  const all = [...view.container.querySelectorAll('canvas')];
  await act(async () => {
    const [o] = Observer.all;
    o!.tell([{ target: all[1]!, isIntersecting: true }]);
    o!.tell([{ target: all[1]!, isIntersecting: false }]);
    await new Promise((r) => setTimeout(r, 40));
  });
  expect(pages).toEqual([]);
});

it('a slide of its own is drawn at once', async () => {
  render(list(1, false));
  await act(() => new Promise((r) => setTimeout(r, 20)));
  expect(pages).toEqual([0, 1, 2]);
  expect(Observer.all).toHaveLength(0);
});
