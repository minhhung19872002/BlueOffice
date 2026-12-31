// @vitest-environment happy-dom
import { cleanup, createEvent, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { SlideSorter, type SlideSorterProps } from '../src/SlideSorter';
import {
  clampSorterZoom,
  copyInto,
  gapAt,
  moveInto,
  settleGap,
  slideInRow,
  type Box,
} from '../src/sorterPlaces';

afterEach(cleanup);

/** Two rows of three slides, 100 wide with gaps of 20. */
const boxes: Box[] = [0, 1, 2, 3, 4].map((index) => ({
  index,
  left: (index % 3) * 120,
  top: Math.floor(index / 3) * 100,
  width: 100,
  height: 60,
}));

/** What the commands make of the slides `0…count-1`. */
function play(cmds: ReturnType<typeof copyInto>['cmds'], count: number): string[] {
  const s = Array.from({ length: count }, (_, i) => String(i));
  for (const c of cmds) {
    if (c.cmd === 'duplicateSlide') s.splice(c.index! + 1, 0, `${s[c.index!]!}'`);
    else if (c.cmd === 'moveSlide') s.splice(c.to, 0, s.splice(c.from, 1)[0]!);
  }
  return s;
}

describe('places in the slide sorter', () => {
  it('keeps the zoom between 20 and 200 %', () => {
    expect([0.1, 0.66, 3].map(clampSorterZoom)).toEqual([0.2, 0.66, 2]);
  });

  it('goes up and down to the nearest slide of the next row', () => {
    expect(slideInRow(boxes, 1, 1)).toBe(4);
    expect(slideInRow(boxes, 2, 1)).toBe(4);
    expect(slideInRow(boxes, 3, -1)).toBe(0);
    expect(slideInRow(boxes, 0, -1)).toBeNull();
  });

  it('finds the gap at a point', () => {
    expect(gapAt(boxes, 10, 30)).toMatchObject({ to: 0, side: 'before' });
    expect(gapAt(boxes, 110, 30)).toMatchObject({ to: 1 });
    expect(gapAt(boxes, 500, 30)).toMatchObject({ to: 3, at: 2, side: 'after' });
    expect(gapAt(boxes, 500, 900)).toMatchObject({ to: 5 });
    expect(gapAt([], 0, 0)).toBeNull();
  });

  it('copies slides into a gap', () => {
    for (const [sel, to, want] of [
      [[0], 2, "0 1 0' 2 3"],
      [[0], 1, "0 0' 1 2 3"],
      [[2], 0, "2' 0 1 2 3"],
      [[0, 2], 4, "0 1 2 3 0' 2'"],
      [[1, 3], 2, "0 1 1' 3' 2 3"],
      [[1, 2], 1, "0 1' 2' 1 2 3"],
    ] as const) {
      const { cmds, placed } = copyInto(sel, to, 4);
      const got = play(cmds, 4);
      expect(got.join(' ')).toBe(want);
      expect(placed.map((i) => got[i])).toEqual(sel.map((x) => `${x}'`));
    }
  });
});

describe('moving into a gap', () => {
  it('moves slides as a block', () => {
    for (const [sel, to, want] of [
      [[0], 3, '1 2 0 3'],
      [[3], 0, '3 0 1 2'],
      [[0, 2], 4, '1 3 0 2'],
      [[1, 3], 0, '1 3 0 2'],
      [[1], 2, '0 1 2 3'],
    ] as const) {
      const { cmds, placed } = moveInto(sel, to, 4);
      const got = play(cmds, 4);
      expect(got.join(' ')).toBe(want);
      expect(placed.map((i) => got[i])).toEqual(sel.map(String));
    }
    expect(moveInto([1], 2, 4).cmds).toEqual([]);
    // The other side of a section boundary is a move, too.
    expect(moveInto([1], 2, 4, 1).cmds).toEqual([{ cmd: 'moveSlide', from: 1, to: 1, section: 1 }]);
  });

  it('puts new slides before the first one or into the section of the gap', () => {
    // Two new slides came behind slide 1.
    expect(play(settleGap({ to: 0, at: 0, side: 'before' }, 2), 4)).toEqual(['1', '2', '0', '3']);
    expect(settleGap({ to: 2, at: 1, side: 'after' }, 2)).toEqual([]);
    expect(settleGap({ to: 2, at: 2, side: 'before' }, 2, 1)).toEqual([
      { cmd: 'moveSlide', from: 3, to: 3, section: 1 },
      { cmd: 'moveSlide', from: 2, to: 2, section: 1 },
    ]);
  });
});

/** A pointer event with the keys held (happy-dom's own drag and wheel events have none). */
const withCtrl = (e: Event, on: boolean) => Object.defineProperty(e, 'ctrlKey', { value: on });
const drop = (el: Element, ctrl = false) => fireEvent(el, withCtrl(createEvent.drop(el), ctrl));

describe('SlideSorter', () => {
  const show = (over: Partial<SlideSorterProps> = {}) => {
    const p: SlideSorterProps = {
      entries: [0, 1, 2].map((index) => ({ kind: 'slide' as const, index })),
      count: 3,
      shown: 1,
      selected: [],
      fullWidth: 1280,
      zoom: 1,
      label: 'Sorter',
      onZoom: vi.fn(),
      onGo: vi.fn(),
      onSelect: vi.fn(),
      onOpen: vi.fn(),
      gap: null,
      onGap: vi.fn(),
      onMove: vi.fn(),
      onMenu: vi.fn(),
      onPaste: vi.fn(),
      exec: vi.fn(),
      header: () => null,
      canvas: (_, width) => <i data-width={width} />,
      name: (i) => `Slide ${i + 1}`,
      hidden: [2],
      effects: [0],
      time: (i) => (i === 0 ? 5000 : null),
      ...over,
    };
    render(<SlideSorter {...p} />);
    return p;
  };

  it('draws a quarter of the slide at 100 %, its time and the hidden ones', () => {
    show();
    const one = screen.getByTestId('sorter-1');
    expect(one.querySelector('i')!.dataset.width).toBe('320');
    expect(one.textContent).toBe('100:05');
    expect(screen.getByTestId('sorter-effect-1')).toBeTruthy();
    expect(screen.queryByTestId('sorter-effect-2')).toBeNull();
    expect(screen.getByTestId('sorter-3').dataset.hidden).toBe('true');
    expect(document.activeElement).toBe(screen.getByTestId('sorter-2'));
  });

  it('works with the keyboard', () => {
    const p = show();
    const at = screen.getByTestId('sorter-2');
    fireEvent.keyDown(at, { key: 'ArrowRight' });
    expect(p.onGo).toHaveBeenLastCalledWith(2);
    fireEvent.keyDown(at, { key: 'Home', shiftKey: true });
    expect(p.onSelect).toHaveBeenLastCalledWith([0, 1]);
    fireEvent.keyDown(at, { key: 'ArrowLeft', ctrlKey: true });
    expect(p.onMove).toHaveBeenLastCalledWith(expect.objectContaining({ to: 0 }), false);
    fireEvent.keyDown(at, { key: 'Enter' });
    expect(p.onOpen).toHaveBeenCalledWith(1);
    fireEvent.keyDown(at, { key: 'Delete' });
    expect(p.exec).toHaveBeenLastCalledWith('slide.delete');
    fireEvent.keyDown(at, { key: 'a', ctrlKey: true });
    expect(p.exec).toHaveBeenLastCalledWith('slide.selectAll');
  });

  it('selects with Ctrl and Shift, zooms with Ctrl and the wheel', () => {
    const p = show();
    fireEvent.click(screen.getByTestId('sorter-3'), { ctrlKey: true });
    expect(p.onSelect).toHaveBeenLastCalledWith([1, 2]);
    fireEvent.click(screen.getByTestId('sorter-1'), { shiftKey: true });
    expect(p.onSelect).toHaveBeenLastCalledWith([0, 1]);
    const wheel = new WheelEvent('wheel', { deltaY: -100, bubbles: true, cancelable: true });
    fireEvent(screen.getByTestId('slide-sorter'), withCtrl(wheel, true));
    expect(p.onZoom).toHaveBeenLastCalledWith(1.1);
    const plain = new WheelEvent('wheel', { deltaY: 100, bubbles: true, cancelable: true });
    screen.getByTestId('slide-sorter').dispatchEvent(plain);
    expect(plain.defaultPrevented).toBe(false);
  });

  it('a drop moves, with Ctrl it copies; the gap has its own menu', () => {
    const p = show();
    fireEvent.dragStart(screen.getByTestId('sorter-1'));
    expect(p.onGo).toHaveBeenLastCalledWith(0);
    fireEvent.dragOver(screen.getByTestId('sorter-3'));
    expect(screen.getByTestId('sorter-3').dataset.drop).toBe('after');
    drop(screen.getByTestId('sorter-3'));
    expect(p.onMove).toHaveBeenLastCalledWith({ to: 3, at: 2, side: 'after' }, false);
    fireEvent.dragStart(screen.getByTestId('sorter-1'));
    drop(screen.getByTestId('sorter-3'), true);
    expect(p.onMove).toHaveBeenLastCalledWith({ to: 3, at: 2, side: 'after' }, true);
    fireEvent.contextMenu(screen.getByTestId('sorter-2'));
    expect(p.onMenu).toHaveBeenLastCalledWith(expect.anything(), false);
    fireEvent.contextMenu(screen.getByTestId('slide-sorter'));
    expect(p.onMenu).toHaveBeenLastCalledWith(expect.anything(), true);
  });

  it('stands before the first slide, and drops on the heading of a section', () => {
    const first = show({ shown: 0 });
    fireEvent.keyDown(screen.getByTestId('sorter-1'), { key: 'ArrowLeft' });
    expect(first.onGap).toHaveBeenLastCalledWith({ to: 0, at: 0, side: 'before' });
    cleanup();
    const p = show({
      shown: 0,
      gap: { to: 0, at: 0, side: 'before' },
      entries: [
        { kind: 'section', index: 0, section: { id: 'a', name: 'A', first: 0, count: 3 } },
        ...[0, 1, 2].map((index) => ({ kind: 'slide' as const, index })),
        { kind: 'section', index: 1, section: { id: 'b', name: 'B', first: 3, count: 0 } },
      ],
      header: (_, section) => <b>{section.name}</b>,
    });
    const one = screen.getByTestId('sorter-1');
    expect(one.dataset.drop).toBe('before');
    expect(one.dataset.picked).toBeUndefined();
    fireEvent.keyDown(one, { key: 'Delete' });
    expect(p.exec).not.toHaveBeenCalled();
    fireEvent.keyDown(one, { key: 'ArrowRight' });
    expect(p.onGo).toHaveBeenLastCalledWith(0);
    fireEvent.dragStart(screen.getByTestId('sorter-2'));
    fireEvent.dragOver(screen.getByText('B'));
    drop(screen.getByText('B'));
    expect(p.onMove).toHaveBeenLastCalledWith({ to: 3, at: -1, side: 'before', section: 1 }, false);
  });
});
