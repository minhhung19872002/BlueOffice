// @vitest-environment happy-dom
import { cleanup, createEvent, fireEvent, render, screen } from '@testing-library/react';
import { useLayoutEffect } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { SlideScroller, slideAt, useSlideWheel, wheelSteps } from '../src/SlideScroller';

afterEach(cleanup);

describe('the scroll bar beside the slide', () => {
  it('adds small wheel steps up to whole notches', () => {
    expect(wheelSteps(100)).toEqual({ steps: 1, rest: 0 });
    expect(wheelSteps(-250)).toEqual({ steps: -2, rest: -50 });
    expect(wheelSteps(40)).toEqual({ steps: 0, rest: 40 });
  });

  it('names the slide of a scroll position', () => {
    expect(slideAt(0, 500, 3)).toBe(0);
    expect(slideAt(760, 500, 3)).toBe(2);
    expect(slideAt(9_000, 500, 3)).toBe(2);
    expect(slideAt(10, 0, 3)).toBe(0);
  });

  it('turns to the slide before and after', () => {
    const onSlide = vi.fn();
    const labels = { previous: 'Previous slide', next: 'Next slide' };
    const { rerender } = render(
      <SlideScroller current={1} count={3} onSlide={onSlide} labels={labels} />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Previous slide' }));
    fireEvent.click(screen.getByRole('button', { name: 'Next slide' }));
    expect(onSlide.mock.calls).toEqual([[0], [2]]);
    rerender(<SlideScroller current={0} count={3} onSlide={onSlide} labels={labels} />);
    expect(screen.getByTestId<HTMLButtonElement>('slide-previous').disabled).toBe(true);
  });

  it('does not turn back when the slide changes again while the bar rests', () => {
    vi.useFakeTimers();
    const height = vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(500);
    const onSlide = vi.fn();
    const labels = { previous: 'Before', next: 'After' };
    const at = (current: number) => (
      <SlideScroller current={current} count={3} onSlide={onSlide} labels={labels} />
    );
    const { rerender, unmount } = render(at(0));
    const bar = screen.getByTestId('slide-scrollbar');
    // Another slide is chosen; the answer to an earlier command shows the first one once more.
    rerender(at(1));
    fireEvent.scroll(bar);
    rerender(at(0));
    vi.advanceTimersByTime(100);
    expect(onSlide).not.toHaveBeenCalled();
    // Dragged by hand it opens its slide.
    bar.scrollTop = 1000;
    fireEvent.scroll(bar);
    vi.advanceTimersByTime(100);
    expect(onSlide.mock.calls).toEqual([[2]]);
    unmount();
    height.mockRestore();
    vi.useRealTimers();
  });

  it('stands at the new slide as soon as it is shown', () => {
    const height = vi.spyOn(HTMLElement.prototype, 'clientHeight', 'get').mockReturnValue(500);
    const labels = { previous: 'Before', next: 'After' };
    let seen = -1;
    /** Reads the bar when the slide is on screen, before the effects that wait for the paint. */
    function Host({ current }: { current: number }) {
      useLayoutEffect(() => {
        seen = screen.getByTestId('slide-scrollbar').scrollTop;
      });
      return <SlideScroller current={current} count={3} onSlide={vi.fn()} labels={labels} />;
    }
    const { rerender } = render(<Host current={0} />);
    rerender(<Host current={2} />);
    expect(seen).toBe(1000);
    height.mockRestore();
  });

  it('leaves the wheel to a 3-D model that is being zoomed', () => {
    const turn = vi.fn();
    const zoom = vi.fn();
    const stage = document.createElement('div');
    stage.innerHTML = '<i></i><b data-pan-zoom="true"></b>';
    document.body.append(stage);
    function Host() {
      useSlideWheel(stage, { turn, zoom });
      return null;
    }
    render(<Host />);
    fireEvent.wheel(stage.querySelector('b')!, { deltaY: 100 });
    expect(turn).not.toHaveBeenCalled();
    fireEvent.wheel(stage.querySelector('i')!, { deltaY: 100 });
    expect(turn).toHaveBeenCalledWith(1);
    // The wheel event of happy-dom has no modifier keys.
    const ctrl = createEvent.wheel(stage.querySelector('i')!, { deltaY: -100 });
    Object.defineProperty(ctrl, 'ctrlKey', { value: true });
    fireEvent(stage.querySelector('i')!, ctrl);
    expect(zoom).toHaveBeenCalledWith(1);
  });
});
