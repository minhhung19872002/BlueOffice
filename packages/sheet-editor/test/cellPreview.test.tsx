// @vitest-environment happy-dom
import type { SheetCommand, SheetHost } from '@blueoffice/platform';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CellPreviewContext, useCellPreview, useShowCells } from '../src/cellPreview';

const bold: SheetCommand = {
  cmd: 'format',
  sheet: 0,
  range: { r0: 0, c0: 0, r1: 0, c1: 0 },
  patch: { bold: true },
};

function Choice() {
  const live = useCellPreview();
  return <button {...live(bold)}>Bold</button>;
}

function Gallery({ host, redraw, open }: { host: SheetHost; redraw: () => void; open: boolean }) {
  const show = useShowCells(host, redraw);
  return (
    <CellPreviewContext.Provider value={show}>{open && <Choice />}</CellPreviewContext.Provider>
  );
}

describe('live preview of the galleries', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => {
    cleanup();
    vi.useRealTimers();
  });
  const wait = (ms: number) => act(() => vi.advanceTimersByTimeAsync(ms));
  const setup = () => {
    const exec = vi.fn((c: SheetCommand) =>
      Promise.resolve({ shown: c.cmd === 'preview' && c.edit !== null }),
    );
    const redraw = vi.fn();
    const host = { exec } as unknown as SheetHost;
    const view = render(<Gallery open host={host} redraw={redraw} />);
    const close = () => view.rerender(<Gallery open={false} host={host} redraw={redraw} />);
    return { exec, redraw, close };
  };

  it('shows a choice the pointer rests on, and the cells again when it leaves', async () => {
    const { exec, redraw } = setup();
    fireEvent.mouseEnter(screen.getByText('Bold'));
    await wait(20);
    expect(exec).not.toHaveBeenCalled();
    await wait(100);
    expect(exec).toHaveBeenLastCalledWith({ cmd: 'preview', edit: bold });
    expect(redraw).toHaveBeenCalledTimes(1);
    fireEvent.mouseLeave(screen.getByText('Bold'));
    await wait(0);
    expect(exec).toHaveBeenLastCalledWith({ cmd: 'preview', edit: null });
    expect(redraw).toHaveBeenCalledTimes(2);
  });

  it('ends with the gallery', async () => {
    const { exec, close } = setup();
    fireEvent.focus(screen.getByText('Bold'));
    await wait(100);
    close();
    await wait(0);
    expect(exec).toHaveBeenLastCalledWith({ cmd: 'preview', edit: null });
  });
});
