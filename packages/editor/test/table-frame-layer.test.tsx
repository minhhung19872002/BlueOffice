// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { TableFrame } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { TableFrameLayer } from '../src/TableFrameLayer';

afterEach(cleanup);

const frame = (rtl: boolean): TableFrame => ({
  page: 0,
  para: 3,
  row: 0,
  text: [105, 195],
  margins: [5, 5],
  rtl,
  starts: true,
  ends: true,
  cells: [{ row: 0, from: 0, to: 1, x: 100, y: 200, w: 100, h: 20 }],
});

// Measured: a right-to-left table has its handles at the top right and the bottom left.
it.each([
  [false, 81, 201, 130],
  [true, 201, 81, 70],
])('handles of a table, right to left: %s', (rtl, moveAt, sizeAt, width) => {
  const run = vi.fn(() => Promise.resolve());
  const f = frame(rtl);
  render(
    <I18nextProvider i18n={createI18n('en-US')}>
      <TableFrameLayer
        box={{ x: 0, y: 0, w: 600, h: 800, k: 1 }}
        frame={f}
        hover={null}
        run={run}
      />
    </I18nextProvider>,
  );
  expect(screen.getByTestId('table-move-handle').style.left).toBe(`${moveAt}px`);
  const size = screen.getByTestId('table-size-handle');
  expect(size.style.left).toBe(`${sizeAt}px`);
  // 30 pt to the right: wider, or narrower when the right edge stays.
  fireEvent.pointerDown(size, { button: 0, clientX: 0, clientY: 0 });
  fireEvent.pointerMove(window, { clientX: 30, clientY: 0 });
  fireEvent.pointerUp(window, { clientX: 30, clientY: 0 });
  expect(run).toHaveBeenCalledWith(f, [
    { cmd: 'tableEdit', edit: { kind: 'resize', width: width * 20, height: null } },
  ]);
});
