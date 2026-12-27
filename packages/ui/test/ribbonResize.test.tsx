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

describe('Named small buttons', () => {
  const item = (id: string, size: 'large' | 'small') => ({
    id,
    label: id,
    icon: null,
    size,
    labelled: size === 'small',
    onSelect: () => undefined,
  });
  const show = () =>
    render(
      <Ribbon
        tabs={[
          {
            id: 't',
            label: 'T',
            groups: [
              {
                id: 'styles',
                label: 'S',
                items: [item('s1', 'large'), item('s2', 'large')],
                compactFirst: true,
                compactNamed: true,
              },
              {
                id: 'edit',
                label: 'E',
                items: [item('e1', 'small'), item('e2', 'small'), item('e3', 'large')],
                smallColumns: true,
                grow: { step: 90, max: 1 },
                namesGrow: true,
              },
            ],
          },
        ]}
      />,
    ).container;

  it('large buttons become a column of named ones before a label goes', async () => {
    widths = { styles: { full: 300, compact: 150 }, edit: { full: 180, compact: 60 } };
    const container = show();
    await act(async () => undefined);
    const styles = container.querySelector('[data-group="styles"]')!;
    expect(styles.getAttribute('data-level')).toBe('compact');
    // Two small buttons in one column, not icons in a grid.
    expect(styles.querySelector('[data-command="s1"]')?.parentElement).toBe(
      styles.querySelector('[data-command="s2"]')?.parentElement,
    );
    expect(container.querySelector('[data-group="edit"]')?.getAttribute('data-level')).toBe('full');
  });

  it('the small names of a group wait for free room', async () => {
    widths = { styles: { full: 200, compact: 150 }, edit: { full: 180, compact: 60 } };
    const grown = (c: HTMLElement) =>
      c.querySelector('[data-group="edit"] [data-ribbon-grown]')?.getAttribute('data-ribbon-grown');
    const tight = show();
    await act(async () => undefined);
    expect(grown(tight)).toBe('0');
    widths = { styles: { full: 100, compact: 90 }, edit: { full: 180, compact: 60 } };
    const wide = show();
    await act(async () => undefined);
    expect(grown(wide)).toBe('90');
  });
});

describe('Compact groups', () => {
  const item = (id: string, more = {}) => ({
    id,
    label: id,
    icon: <i />,
    onSelect: () => undefined,
    ...more,
  });
  const show = async (group: object) => {
    widths = { g: { full: 500, compact: 300 } };
    const { container } = render(
      <Ribbon
        tabs={[{ id: 't', label: 'T', groups: [{ id: 'g', label: 'G', items: [], ...group }] }]}
      />,
    );
    await act(async () => undefined);
    const node = container.querySelector('[data-group="g"]')!;
    expect(node.getAttribute('data-level')).toBe('compact');
    return node;
  };

  it('a group of two rows takes three, each in its own order', async () => {
    const node = await show({
      items: [
        item('a', { row: 1, compactRow: 1 }),
        item('b', { row: 1, compactRow: 3, compactOrder: 1 }),
        item('c', { row: 2, compactRow: 2 }),
        item('d', { row: 2, compactRow: 3, compactOrder: 0 }),
      ],
    });
    const rows = [...node.querySelectorAll('[class*="itemRow"]')].map((r) =>
      [...r.querySelectorAll('[data-command]')].map((b) => b.getAttribute('data-command')),
    );
    expect(rows).toEqual([['a'], ['c'], ['d', 'b']]);
  });

  it('a named group keeps its large button and drops the last names', async () => {
    const node = await show({
      compactNamed: true,
      items: [
        item('big', { compactAs: 'large' }),
        item('named'),
        item('icon', { size: 'small', labelled: true, compactAs: 'icon' }),
      ],
    });
    const button = (id: string) => node.querySelector(`[data-command="${id}"]`)!;
    expect(button('big').className).not.toContain('small');
    expect(button('named').className).toContain('small');
    expect(button('named').querySelector('[class*="srOnly"]')).toBeNull();
    expect(button('icon').querySelector('[class*="srOnly"]')).not.toBeNull();
  });
});
