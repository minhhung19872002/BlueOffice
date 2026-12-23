// @vitest-environment happy-dom
import { act, render } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Ribbon } from '../src/Ribbon';

/** Widths of the groups by id and level, as a gallery that fills in later changes them. */
let widths: Record<string, Record<string, number>>;
let observers: { cb: () => void; nodes: Set<Element> }[];

const measure = (node: Element) => {
  const e = node as HTMLElement;
  return widths[e.dataset.group ?? '']?.[e.dataset.level ?? ''] ?? 0;
};

beforeEach(() => {
  widths = { a: { full: 200, compact: 90 }, gallery: { full: 60, compact: 50 } };
  observers = [];
  vi.stubGlobal(
    'ResizeObserver',
    class {
      nodes = new Set<Element>();
      constructor(cb: ResizeObserverCallback) {
        const fire = () =>
          cb(
            [...this.nodes].map((target) => ({ target }) as ResizeObserverEntry),
            this,
          );
        observers.push({ cb: fire, nodes: this.nodes });
      }
      observe(n: Element) {
        this.nodes.add(n);
      }
      unobserve(n: Element) {
        this.nodes.delete(n);
      }
      disconnect() {
        this.nodes.clear();
      }
    },
  );
  vi.spyOn(HTMLElement.prototype, 'clientWidth', 'get').mockReturnValue(400);
  vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(function (
    this: HTMLElement,
  ) {
    return { width: measure(this) } as DOMRect;
  });
});
afterEach(() => {
  vi.unstubAllGlobals();
  vi.restoreAllMocks();
});

describe('Ribbon groups that grow by themselves', () => {
  it('plans again when a gallery fills in, also when the first report has its new size', async () => {
    const item = (id: string) => ({ id, label: id, icon: null, onSelect: () => undefined });
    const { container } = render(
      <Ribbon
        tabs={[
          {
            id: 't',
            label: 'T',
            groups: [
              { id: 'a', label: 'A', items: [item('a1')] },
              { id: 'gallery', label: 'G', items: [item('g1')], compactFirst: true },
            ],
          },
        ]}
      />,
    );
    await act(async () => undefined);
    const level = () =>
      container.querySelector('[data-group="gallery"]')?.getAttribute('data-level');
    expect(level()).toBe('full');
    widths.gallery = { full: 300, compact: 150 };
    act(() => observers.filter((o) => o.nodes.size > 0).forEach((o) => o.cb()));
    expect(level()).toBe('compact');
    expect(container.querySelector('[data-group="a"]')?.getAttribute('data-level')).toBe('full');
  });
});
