// @vitest-environment happy-dom
import type { SheetHost, SheetPlaces, WorkbookInfo } from '@blueoffice/platform';
import { act, cleanup, renderHook } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { rangeOf, single } from '../src/grid';
import { renamed, selectionOf, topLeftOf, usePlaces, type PlacesOptions } from '../src/places';

const book = (...names: string[]) =>
  ({ sheets: names.map((name) => ({ name, frozenRows: 0, frozenCols: 0 })) }) as WorkbookInfo;

/** Cells of 50 × 10 points. */
const host = () => ({
  exec: vi.fn(async () => null),
  hitTest: vi.fn(async (v: { scrollX: number; scrollY: number }, x: number, y: number) => ({
    row: Math.floor((y + v.scrollY) / 10),
    col: Math.floor((x + v.scrollX) / 50),
  })),
  rangeRect: vi.fn(async (_: unknown, row: number, col: number) => ({
    x: col * 50,
    y: row * 10,
    w: 50,
    h: 10,
  })),
});

const places: SheetPlaces = {
  active: 1,
  sheets: [
    { active: [0, 0], range: [0, 0, 0, 0], topLeft: [0, 0] },
    { active: [6, 3], range: [4, 1, 6, 3], topLeft: [20, 2] },
  ],
};

describe('places of the sheets', () => {
  afterEach(cleanup);

  it('reads the selection of a file', () => {
    const s = selectionOf(places.sheets[1]);
    expect(rangeOf(s)).toEqual({ r0: 4, c0: 1, r1: 6, c1: 3 });
    expect(s.anchor).toEqual({ row: 6, col: 3 });
    expect(s.active).toEqual({ row: 6, col: 3 });
    expect(selectionOf(undefined)).toEqual(single({ row: 0, col: 0 }));
  });

  it('knows a renamed sheet from a moved or deleted one', () => {
    expect(renamed(['A', 'B'], ['A', 'C'])).toEqual(['B', 'C']);
    expect(renamed(['A', 'B'], ['B', 'A'])).toBeNull();
    expect(renamed(['A', 'B'], ['A'])).toBeNull();
    expect(renamed(['A'], ['A'])).toBeNull();
  });

  it('says the first cell shown', async () => {
    const h = host() as unknown as SheetHost;
    expect(await topLeftOf(h, 0, undefined, { x: 0, y: 0 })).toEqual([0, 0]);
    expect(await topLeftOf(h, 0, undefined, { x: 100, y: 200 })).toEqual([20, 2]);
  });

  it('brings a sheet back to where it was and tells the file', async () => {
    const h = host();
    const scrollTo = vi.fn();
    const makeRoom = vi.fn();
    const start: PlacesOptions = {
      host: h as unknown as SheetHost,
      info: null,
      sheet: 0,
      selection: single({ row: 0, col: 0 }),
      scroll: { x: 0, y: 0 },
      scale: 2,
      scroller: { current: { scrollTo } as unknown as HTMLElement },
      laidOut: null,
      makeRoom,
    };
    const { result, rerender } = renderHook((p: PlacesOptions) => usePlaces(p), {
      initialProps: start,
    });
    const info = book('A', 'B');
    const first = result.current.opened(info, places);
    expect(first.sheet).toBe(1);
    // It scrolls once the sheet has its size.
    let now: PlacesOptions = { ...start, info, sheet: 1, selection: first.selection };
    await act(async () => rerender(now));
    expect(scrollTo).not.toHaveBeenCalled();
    // The place may be past the used cells.
    expect(makeRoom).toHaveBeenCalledWith(1, { x: 100, y: 200 });
    now = { ...now, laidOut: 1 };
    await act(async () => rerender(now));
    expect(scrollTo).toHaveBeenCalledWith(200, 400);
    now = { ...now, scroll: { x: 100, y: 200 } };
    await act(async () => rerender(now));

    // To the other sheet and back, with the sheet renamed meanwhile.
    let selection = single({ row: 9, col: 9 });
    act(() => void (selection = result.current.enter(0)));
    expect(selection.active).toEqual({ row: 0, col: 0 });
    now = { ...now, sheet: 0, laidOut: 0, selection, scroll: { x: 0, y: 0 } };
    await act(async () => rerender(now));
    now = { ...now, info: book('A', 'New') };
    await act(async () => rerender(now));
    scrollTo.mockClear();
    await act(async () => {
      selection = result.current.enter(1);
      now = { ...now, sheet: 1, laidOut: 1, selection };
      rerender(now);
    });
    expect(selection).toEqual(first.selection);
    expect(scrollTo).toHaveBeenCalledWith(200, 400);
    now = { ...now, scroll: { x: 100, y: 200 } };
    await act(async () => rerender(now));

    await result.current.store([0, 1]);
    expect(h.exec).toHaveBeenCalledWith({
      cmd: 'setPlaces',
      active: 1,
      group: [0, 1],
      sheets: [
        { sheet: 0, active: [0, 0], range: [0, 0, 0, 0], topLeft: [0, 0] },
        { sheet: 1, active: [6, 3], range: [4, 1, 6, 3], topLeft: [20, 2] },
      ],
    });
  });
});
