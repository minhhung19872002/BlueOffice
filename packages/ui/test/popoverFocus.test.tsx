// @vitest-environment happy-dom
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { Popover } from '../src/Popover';

afterEach(cleanup);

/** A document, a gallery whose choice has the focus, and a pane a command may go to. */
function setup() {
  render(
    <div className="bo-root">
      <input aria-label="Document" />
      <input aria-label="Pane" />
      <Popover label="Gallery" trigger="Gallery">
        {(close) => (
          <>
            <button type="button" onClick={close}>
              Apply
            </button>
            <button
              type="button"
              onClick={() => {
                close();
                screen.getByLabelText('Pane').focus();
              }}
            >
              Open the pane
            </button>
          </>
        )}
      </Popover>
    </div>,
  );
  screen.getByLabelText('Document').focus();
  // A click with the mouse: the document keeps the focus until the gallery takes it.
  fireEvent.click(screen.getByRole('button', { name: 'Gallery' }), { detail: 1 });
}

describe('Popover focus', () => {
  it.each(['Apply', 'Escape'])('goes back to the document after %s', (how) => {
    setup();
    const apply = screen.getByText('Apply');
    apply.focus();
    if (how === 'Escape') fireEvent.keyDown(apply, { key: 'Escape' });
    else fireEvent.click(apply);
    expect(screen.queryByText('Apply')).toBeNull();
    expect(document.activeElement).toBe(screen.getByLabelText('Document'));
  });

  it('stays where the command moved it', () => {
    setup();
    const open = screen.getByText('Open the pane');
    open.focus();
    fireEvent.click(open);
    expect(screen.queryByText('Open the pane')).toBeNull();
    expect(document.activeElement).toBe(screen.getByLabelText('Pane'));
  });

  it('stays in the pane when a click there closes the gallery', () => {
    setup();
    const pane = screen.getByLabelText('Pane');
    fireEvent.mouseDown(pane);
    pane.focus();
    expect(screen.queryByText('Apply')).toBeNull();
    expect(document.activeElement).toBe(pane);
  });
});
