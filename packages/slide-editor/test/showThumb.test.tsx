// @vitest-environment happy-dom
import { cleanup, render } from '@testing-library/react';
import { useRef } from 'react';
import { afterEach, expect, it, vi } from 'vitest';
import { useShowThumb } from '../src/showThumb';

function List({ index, view = 'normal' }: { index: number; view?: string }) {
  const list = useRef<HTMLElement | null>(null);
  useShowThumb(list, index, view);
  return (
    <nav ref={list}>
      {[1, 2, 3].map((n) => (
        <button key={n} type="button" data-testid={`thumb-${n}`} />
      ))}
    </nav>
  );
}

afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

it('shows the thumbnail of the slide that became the current one, once', () => {
  const seen: (string | null)[] = [];
  vi.spyOn(Element.prototype, 'scrollIntoView').mockImplementation(function (this: Element, how) {
    expect(how).toEqual({ block: 'nearest' });
    seen.push(this.getAttribute('data-testid'));
  });
  const { rerender } = render(<List index={0} />);
  rerender(<List index={2} />);
  rerender(<List index={2} />);
  expect(seen).toEqual(['thumb-1', 'thumb-3']);
  // The list is made again after the slide sorter; a slide in a closed section is not in it.
  rerender(<List index={2} view="sorter" />);
  rerender(<List index={9} view="sorter" />);
  expect(seen).toEqual(['thumb-1', 'thumb-3', 'thumb-3']);
});
