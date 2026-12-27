// @vitest-environment happy-dom
import { createI18n } from '@blueoffice/i18n';
import type { SheetCommand, SheetHost, SlideInkObject } from '@blueoffice/platform';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { SheetDrawHub, useSheetDraw, type SheetDrawHost } from '../src/sheetDraw';

const INK: SlideInkObject = {
  id: 3,
  name: 'Ink 1',
  rect: [100, 100, 40, 1],
  strokes: [
    {
      points: [
        [100, 100, 2],
        [140, 100, 2],
      ],
      color: '000000',
      opacity: 1,
      highlighter: false,
      rectTip: false,
    },
  ],
};
/** Headings of 40 by 20 px at 2 px a point. */
const AREA = { left: 40, top: 20, width: 760, height: 580 };

function setup(over: Partial<SheetDrawHost> = {}) {
  const sent: SheetCommand[] = [];
  const answer = async (cmd: SheetCommand): Promise<unknown> => {
    sent.push(cmd);
    if (cmd.cmd === 'ink') return { objects: [INK], hidden: false };
    if (cmd.cmd === 'addInk') return { index: 4 };
    if (cmd.cmd === 'inkToShapes') return { shapes: ['circle'], kept: 1 };
    if (cmd.cmd === 'deleteInk') return { count: 0 };
    return { changed: true };
  };
  const i18n = createI18n('en-US');
  const hub = new SheetDrawHub();
  const notes: string[] = [];
  const onSelect = vi.fn();
  const base: SheetDrawHost = {
    t: (key, o) => i18n.t(key, o ?? {}),
    hub,
    host: { exec: answer } as unknown as SheetHost,
    sheet: 1,
    view: { sheet: 1, scrollX: 5, scrollY: 6, width: 400, height: 300 },
    scale: 2,
    area: AREA,
    revision: 0,
    workbook: 1,
    selected: [],
    exec: (cmd) => answer(cmd) as Promise<never>,
    onSelect,
    repaint: vi.fn(),
    notify: (x) => notes.push(x),
    focus: vi.fn(),
    ...over,
  };
  const Probe = (p: SheetDrawHost) => {
    const d = useSheetDraw(p);
    return (
      <>
        <output data-testid="tool">{`${d.state.tool} ${d.hidden}`}</output>
        {d.layer}
      </>
    );
  };
  const view = render(<Probe {...base} />);
  const run = (id: string) => act(() => hub.run(id));
  const drag = async (points: [number, number][]) => {
    const layer = screen.getByTestId('draw-layer');
    const [first, ...rest] = points;
    const at = ([x, y]: [number, number]) => ({ clientX: x, clientY: y, pointerId: 1, button: 0 });
    await act(async () => {
      fireEvent.pointerDown(layer, at(first!));
      for (const p of rest) fireEvent.pointerMove(layer, at(p));
      fireEvent.pointerUp(layer, at(points.at(-1)!));
    });
  };
  return { sent, notes, onSelect, base, view, Probe, run, drag };
}

describe('Draw tab over the cells', () => {
  beforeEach(() => {
    // The layer fills the cell area, whose corner is the origin of the pointer here.
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockReturnValue({
      left: 0,
      top: 0,
      width: AREA.width,
      height: AREA.height,
    } as DOMRect);
  });
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it('sends a stroke in points of the view and keeps the pen in hand', async () => {
    const { sent, run, drag } = setup();
    expect(screen.queryByTestId('draw-layer')).toBeNull();
    await run('draw.color.red');
    await drag([
      [20, 40],
      [60, 40],
    ]);
    const add = sent.find((c) => c.cmd === 'addInk');
    expect(add).toMatchObject({
      sheet: 1,
      view: { scrollX: 5, scrollY: 6, width: 400, height: 300 },
      name: 'Ink',
    });
    // 20 px are 10 points, after 20 points of row headings.
    expect(add?.cmd === 'addInk' && add.stroke.points[0]).toEqual([30, 30]);
    expect(add).not.toHaveProperty('autoShape');
    expect(screen.getByTestId('tool').textContent).toBe('pen false');
    await run('draw.autoShape');
    await drag([
      [20, 40],
      [60, 40],
    ]);
    expect(sent.filter((c) => c.cmd === 'addInk').at(-1)).toMatchObject({ autoShape: 'Shape' });
  });

  it('selects the ink in the lasso as objects and puts the lasso down', async () => {
    const { sent, run, drag, onSelect, notes } = setup();
    await run('draw.lasso');
    await waitFor(() => expect(sent.some((c) => c.cmd === 'ink')).toBe(true));
    // The ink is 80 to 120 points right of the headings, 90 below them.
    await drag([
      [150, 160],
      [250, 160],
      [250, 200],
      [150, 200],
    ]);
    expect(onSelect).toHaveBeenLastCalledWith([3]);
    expect(notes.at(-1)).toBe('1 ink strokes selected');
    expect(screen.getByTestId('tool').textContent).toBe('select false');
  });

  it('erases along the path, in the mode of the eraser', async () => {
    const { sent, run, drag } = setup();
    await run('draw.eraserPoint');
    await drag([
      [0, 0],
      [10, 0],
    ]);
    expect(sent.find((c) => c.cmd === 'eraseInk')).toMatchObject({
      mode: 'point',
      points: [
        [20, 10],
        [25, 10],
      ],
    });
  });

  it('puts the pen down with Escape, but not in a dialog', async () => {
    const { run } = setup();
    await run('draw.pen');
    const dialog = document.body.appendChild(document.createElement('div'));
    dialog.setAttribute('role', 'dialog');
    act(() => void fireEvent.keyDown(dialog, { key: 'Escape' }));
    expect(screen.getByTestId('tool').textContent).toBe('pen false');
    act(() => void fireEvent.keyDown(document.body, { key: 'Escape' }));
    expect(screen.getByTestId('tool').textContent).toBe('select false');
    dialog.remove();
  });

  it('hides ink until a pen is taken or another workbook is opened', async () => {
    const { run, sent, base, view, Probe } = setup();
    await run('review.hideInk');
    expect(screen.getByTestId('tool').textContent).toBe('select true');
    expect(base.repaint).toHaveBeenCalled();
    await run('draw.pen');
    expect(sent.filter((c) => c.cmd === 'hideInk')).toEqual([
      { cmd: 'hideInk', hidden: true },
      { cmd: 'hideInk', hidden: false },
    ]);
    await run('review.hideInk');
    view.rerender(<Probe {...base} workbook={2} />);
    expect(screen.getByTestId('tool').textContent).toBe('pen false');
  });

  it('converts the selected ink, or all of it when other objects are selected', async () => {
    const one = setup({ selected: [3, 7] });
    await one.run('draw.inkToShape');
    expect(one.sent.at(-1)).toMatchObject({ cmd: 'inkToShapes', indexes: [3], name: 'Shape' });
    expect(one.notes.at(-1)).toBe('Converted 1 shapes; 1 strokes kept as ink.');
    cleanup();
    const all = setup({ selected: [7] });
    await all.run('draw.inkToShape');
    expect(all.sent.at(-1)).toMatchObject({ indexes: [] });
    await all.run('review.deleteInk');
    expect(all.notes.at(-1)).toBe('This sheet has no ink.');
  });

  it('puts a ruler over the cells to draw along', async () => {
    const { run } = setup();
    await run('draw.ruler');
    // It is there to draw along: with the pen.
    expect(screen.getByTestId('tool').textContent).toBe('pen false');
    expect(screen.getByRole('slider', { name: /ruler/i })).toBeTruthy();
    await run('draw.ruler');
    expect(screen.queryByRole('slider', { name: /ruler/i })).toBeNull();
  });
});
