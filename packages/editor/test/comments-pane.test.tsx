// @vitest-environment happy-dom
import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { CommentsPanel } from '../src/ReviewPanel';

afterEach(cleanup);

const pane = (write: boolean, onWriting = vi.fn()) => (
  <CommentsPanel
    embedded
    review={null}
    run={vi.fn()}
    language="en-US"
    onClose={vi.fn()}
    write={write}
    onWriting={onWriting}
  />
);

describe('CommentsPanel', () => {
  it('leaves the keyboard on the page when it comes back with the document', () => {
    render(pane(false));
    expect(document.activeElement).not.toBe(screen.getByTestId('comment-input'));
  });

  it('takes the keyboard for a new comment, also when it is open already', () => {
    const onWriting = vi.fn();
    const { rerender } = render(pane(false, onWriting));
    rerender(pane(true, onWriting));
    expect(document.activeElement).toBe(screen.getByTestId('comment-input'));
    expect(onWriting).toHaveBeenCalledOnce();
  });
});
