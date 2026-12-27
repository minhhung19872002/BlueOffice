// @vitest-environment happy-dom
import type { DocumentView } from '@blueoffice/canvas-host';
import type { DocInkObject, EditCommand, EditResult } from '@blueoffice/platform';
import { act, cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { CommandRegistry } from '../src/commands';
import {
  DOC_DRAW_COMMANDS,
  DocDrawHub,
  NUDGE,
  NUDGE_SMALL,
  nudgeOf,
  pickInk,
  pickedInk,
  registerDocDrawCommands,
  useDocDraw,
  type DocDrawHost,
} from '../src/draw/docDraw';

const PAGE = { width: 600, height: 800 };

const partOf = (id: number) => `/word/ink/ink${id + 1}.xml`;

const ink = (id: number, page: number, x: number, y: number): DocInkObject => ({
  id,
  at: [id, 0],
  part: partOf(id),
  page,
  name: '',
  rect: [x, y, 40, 20],
  strokes: [
    {
      points: [
        [x, y, 2],
        [x + 40, y + 20, 2],
      ],
      color: '000000',
      opacity: 1,
      highlighter: false,
      rectTip: false,
    },
  ],
});

/** An engine that keeps what it was sent. */
function setup(objects: DocInkObject[] = [], over: Partial<DocDrawHost> = {}) {
  const sent: EditCommand[] = [];
  const notes: [string, Record<string, string> | undefined][] = [];
  let hidden = false;
  let made: NonNullable<EditResult['ink']>['converted'];
  const run = vi.fn(async (c: EditCommand) => {
    sent.push(c);
    if (c.cmd === 'hideInk') hidden = c.hidden;
    if (c.cmd === 'addInk') hidden = false;
    return {
      ink: {
        ...(c.cmd === 'addInk'
          ? {}
          : { objects, canvases: [{ at: [3, 0], page: 1, rect: [50, 60, 300, 180] }] }),
        hidden,
        ...(c.cmd === 'inkInfo' && c.backdrop !== undefined
          ? { backdrop: { ...PAGE, commands: [] } }
          : {}),
        ...(made ? { converted: made } : {}),
      },
    } as unknown as EditResult;
  });
  const scroller = document.createElement('div');
  const input = document.createElement('textarea');
  const sheets = [document.createElement('div'), document.createElement('div')];
  scroller.append(input, ...sheets);
  document.body.append(scroller);
  const view = {
    zoom: 0.75, // one CSS pixel per point
    scroller,
    pagesInView: [0, 1],
    pageElement: (i: number) => sheets[i] ?? null,
    stores: { glyphs: { ensure: async () => {} }, images: { ensure: async () => {} } },
  } as unknown as DocumentView;
  const hub = new DocDrawHub();
  const registry = new CommandRegistry<object>();
  registerDocDrawCommands(registry, hub);
  const onTool = vi.fn();
  const focus = vi.fn();
  const views = () => [view];
  const pages = [PAGE, PAGE];
  function Probe(p: Partial<DocDrawHost>) {
    const draw = useDocDraw({
      t: (key) => key,
      hub,
      enabled: true,
      document: 1,
      pages,
      page: 0,
      zoom: 1,
      revision: 0,
      views,
      run,
      read: run,
      onTool,
      focus,
      notify: (key, params) => notes.push([key, params]),
      ...over,
      ...p,
    });
    return (
      <>
        <button>ribbon</button>
        {draw.layer}
      </>
    );
  }
  const ui = render(<Probe />);
  const exec = async (id: string) => {
    await act(async () => {
      await registry.execute(id, {});
    });
  };
  const edits = () => sent.filter((c) => c.cmd !== 'inkInfo');
  return {
    ui,
    Probe,
    sent,
    edits,
    notes,
    registry,
    exec,
    onTool,
    focus,
    input,
    convert: (c: typeof made) => (made = c),
  };
}

const layer = (page = 0) => screen.getAllByTestId('draw-layer')[page]!;
type Pointer = Partial<PointerEventInit> & { pressure?: number };
function drag(el: Element, pts: [number, number][], o: Pointer = {}) {
  const base = { button: 0, pointerId: 1, pointerType: 'mouse', ...o };
  const [first, ...rest] = pts;
  fireEvent.pointerDown(el, { ...base, clientX: first![0], clientY: first![1] });
  for (const [x, y] of rest) fireEvent.pointerMove(el, { ...base, clientX: x, clientY: y });
  fireEvent.pointerUp(el, { ...base, clientX: pts.at(-1)![0], clientY: pts.at(-1)![1] });
}

beforeEach(() => {
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockReturnValue(
    new DOMRect(0, 0, PAGE.width, PAGE.height),
  );
});
afterEach(() => {
  cleanup();
  document.body.replaceChildren();
  vi.restoreAllMocks();
});

describe('Draw tab of BlueDoc', () => {
  it('keeps every command in the registry and only draws on the page view', () => {
    const { registry, ui, Probe } = setup();
    for (const id of DOC_DRAW_COMMANDS) expect(registry.isEnabled(id, {}), id).toBe(true);
    ui.rerender(<Probe enabled={false} />);
    expect(registry.isEnabled('draw.pen', {})).toBe(false);
    expect(registry.isEnabled('review.hideInk', {})).toBe(true);
    ui.rerender(<Probe enabled={false} document={null} />);
    expect(registry.isEnabled('review.hideInk', {})).toBe(false);
  });

  it('draws a stroke on the page under the pen, with its pressure', async () => {
    const h = setup();
    expect(screen.queryByTestId('draw-layer')).toBeNull();
    await h.exec('draw.pen');
    await h.exec('draw.color.red');
    await h.exec('draw.width.bold');
    expect(h.onTool).toHaveBeenCalled();
    expect(h.focus).toHaveBeenCalled();
    drag(
      layer(1),
      [
        [100, 100],
        [120, 110],
        [150, 120],
      ],
      { pointerType: 'pen', pressure: 0.8 },
    );
    expect(h.edits()).toMatchObject([
      {
        cmd: 'addInk',
        page: 1,
        stroke: {
          points: [
            [100, 100],
            [120, 110],
            [150, 120],
          ],
          pressure: [0.8, 0.8, 0.8],
          color: 'C8261E',
          width: 6,
        },
      },
    ]);
    // A mouse has no pressure.
    drag(layer(0), [
      [10, 10],
      [30, 10],
    ]);
    await waitFor(() => expect(h.edits()).toHaveLength(2));
    expect((h.edits()[1] as { stroke: object }).stroke).not.toHaveProperty('pressure');
  });

  it('leaves the fingers to scrolling when drawing with touch is off', async () => {
    const h = setup();
    await h.exec('draw.pen');
    const line: [number, number][] = [
      [10, 10],
      [50, 50],
    ];
    drag(layer(), line, { pointerType: 'touch' });
    expect(h.edits()).toHaveLength(1);
    await h.exec('draw.touch');
    expect(h.registry.isChecked('draw.touch', {})).toBe(false);
    drag(layer(), line, { pointerType: 'touch' });
    expect(h.edits()).toHaveLength(1);
    drag(layer(), line, { pointerType: 'pen' });
    expect(h.edits()).toHaveLength(2);
  });

  it('erases with the eraser, and with the eraser end of a pen', async () => {
    const h = setup([ink(0, 0, 100, 100)]);
    await h.exec('draw.eraserPoint');
    drag(layer(), [
      [100, 100],
      [110, 105],
    ]);
    expect(h.edits()).toMatchObject([
      {
        cmd: 'eraseInk',
        page: 0,
        mode: 'point',
        points: [
          [100, 100],
          [110, 105],
        ],
      },
    ]);
    await h.exec('draw.pen');
    drag(
      layer(),
      [
        [100, 100],
        [110, 105],
      ],
      { pointerType: 'pen', button: 5 },
    );
    expect(h.edits()[1]).toMatchObject({ cmd: 'eraseInk', mode: 'stroke' });
  });

  it('picks ink with the lasso, drags it, moves it with the arrows and deletes it', async () => {
    const h = setup([ink(0, 0, 100, 100), ink(1, 0, 300, 300), ink(2, 1, 100, 100)]);
    await h.exec('draw.lasso');
    await waitFor(() => expect(h.sent.some((c) => c.cmd === 'inkInfo')).toBe(true));
    drag(layer(), [
      [90, 90],
      [160, 90],
      [160, 140],
      [90, 140],
    ]);
    expect(h.notes.at(-1)).toEqual(['drawTools.picked', { count: '1' }]);
    expect(screen.getAllByTestId('draw-picked')).toHaveLength(1);
    // A drag from the picked ink moves it.
    const parts = [partOf(0)];
    drag(layer(), [
      [120, 110],
      [140, 115],
    ]);
    expect(h.edits()).toEqual([{ cmd: 'moveInk', objects: [[0, 0]], parts, dx: 20, dy: 5 }]);
    await act(async () => {
      fireEvent.keyDown(h.input, { key: 'ArrowDown' });
    });
    await act(async () => {
      fireEvent.keyDown(h.input, { key: 'ArrowLeft', ctrlKey: true });
    });
    expect(h.edits().slice(1)).toEqual([
      { cmd: 'moveInk', objects: [[0, 0]], parts, dx: 0, dy: NUDGE },
      { cmd: 'moveInk', objects: [[0, 0]], parts, dx: -NUDGE_SMALL, dy: 0 },
    ]);
    // Keys of the ribbon are its own.
    fireEvent.keyDown(screen.getByText('ribbon'), { key: 'Delete' });
    expect(h.edits()).toHaveLength(3);
    await act(async () => {
      fireEvent.keyDown(h.input, { key: 'Delete' });
    });
    expect(h.edits()[3]).toEqual({ cmd: 'deleteInk', objects: [[0, 0]], parts });
    fireEvent.keyDown(h.input, { key: 'Escape' });
    expect(screen.queryByTestId('draw-layer')).toBeNull();
    expect(h.registry.isChecked('draw.select', {})).toBe(true);
  });

  it('sends nothing for ink that is being deleted', async () => {
    const h = setup([ink(0, 0, 100, 100), ink(1, 0, 100, 100)]);
    await h.exec('draw.nextInk');
    // The keys come before the first answer: the place is another stroke's by then.
    await act(async () => {
      fireEvent.keyDown(h.input, { key: 'Delete' });
      fireEvent.keyDown(h.input, { key: 'Delete' });
      fireEvent.keyDown(h.input, { key: 'ArrowRight' });
    });
    expect(h.edits()).toEqual([{ cmd: 'deleteInk', objects: [[0, 0]], parts: [partOf(0)] }]);
    expect(screen.queryAllByTestId('draw-picked')).toHaveLength(0);
  });

  it('picks ink without a pointer', async () => {
    const h = setup([ink(0, 0, 100, 100), ink(1, 1, 100, 100), ink(2, 0, 300, 300)]);
    await h.exec('draw.nextInk');
    await act(async () => {
      fireEvent.keyDown(h.input, { key: 'ArrowRight' });
    });
    await h.exec('draw.nextInk');
    await act(async () => {
      fireEvent.keyDown(h.input, { key: 'ArrowRight' });
    });
    await h.exec('draw.selectAllInk');
    await act(async () => {
      fireEvent.keyDown(h.input, { key: 'ArrowRight' });
    });
    expect(h.edits().map((c) => (c as { objects: unknown }).objects)).toEqual([
      [[0, 0]],
      [[2, 0]],
      [
        [0, 0],
        [2, 0],
      ],
    ]);
  });

  it('turns the ink of the page, or the picked ink, into shapes', async () => {
    const h = setup([ink(0, 0, 100, 100), ink(1, 1, 100, 100)]);
    h.convert({ shapes: [{ kind: 'line' }], kept: 2 });
    await h.exec('draw.inkToShape');
    expect(h.edits()).toEqual([{ cmd: 'inkToShapes', objects: [[0, 0]], parts: [partOf(0)] }]);
    expect(h.notes.at(-1)).toEqual(['drawTools.converted', { count: '1', kept: '2' }]);
    const empty = setup([]);
    await empty.exec('draw.inkToShape');
    expect(empty.edits()).toEqual([]);
    expect(empty.notes.at(-1)?.[0]).toBe('docDraw.noInkOnPage');
  });

  it('offers a line drawn in the automatic mode to the next stroke for its arrowhead', async () => {
    const h = setup();
    h.convert({ shapes: [{ at: [4, 0], kind: 'line' }], kept: 0 });
    await h.exec('draw.autoShape');
    const line: [number, number][] = [
      [10, 10],
      [90, 90],
    ];
    await act(async () => drag(layer(), line));
    await act(async () => drag(layer(), line));
    await act(async () => drag(layer(1), line));
    expect(h.edits().map((c) => (c as { attachTo?: unknown }).attachTo)).toEqual([
      undefined,
      [4, 0],
      undefined,
    ]);
  });

  it('hides the ink and shows it again when something is drawn or another document opens', async () => {
    const h = setup();
    await h.exec('review.hideInk');
    expect(h.edits()).toEqual([{ cmd: 'hideInk', hidden: true }]);
    expect(h.registry.isChecked('review.hideInk', {})).toBe(true);
    await h.exec('draw.pen');
    await act(async () =>
      drag(layer(), [
        [10, 10],
        [40, 40],
      ]),
    );
    expect(h.registry.isChecked('review.hideInk', {})).toBe(false);
    await h.exec('review.hideInk');
    h.ui.rerender(<h.Probe document={2} />);
    expect(h.registry.isChecked('review.hideInk', {})).toBe(false);
  });

  it('replays the ink of the page and stops with Escape', async () => {
    const h = setup([ink(0, 0, 100, 100)]);
    await h.exec('draw.replay');
    expect(h.sent.at(-1)).toEqual({ cmd: 'inkInfo', backdrop: 0 });
    expect(screen.getByTestId('ink-replay')).toBeTruthy();
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByTestId('ink-replay')).toBeNull();
  });
});

describe('picked ink', () => {
  it('stays picked while it is only moved, not when it became other ink', () => {
    const list = [ink(0, 0, 10, 10), ink(1, 0, 50, 50)];
    const picks = pickInk(list, [1]);
    expect(pickedInk([list[0]!, ink(1, 0, 90, 90)], picks)).toHaveLength(1);
    expect(pickedInk([list[0]!], picks)).toEqual([]);
    const erased = {
      ...ink(1, 0, 50, 50),
      rect: [50, 50, 12, 9] as [number, number, number, number],
    };
    expect(pickedInk([list[0]!, erased], picks)).toEqual([]);
  });

  it('moves with the arrow keys only', () => {
    expect(nudgeOf('ArrowUp', false)).toEqual([0, -NUDGE]);
    expect(nudgeOf('a', false)).toBeNull();
  });

  it('puts a drawing canvas into the text and shows where the canvases are', async () => {
    const h = setup();
    await h.exec('draw.pen');
    await waitFor(() => expect(document.querySelectorAll('svg rect[width="300"]')).toHaveLength(1));
    const edge = document.querySelector('svg rect[width="300"]')!;
    expect([edge.getAttribute('x'), edge.getAttribute('y')]).toEqual(['50', '60']);
    await h.exec('draw.canvas');
    expect(h.edits()).toEqual([{ cmd: 'insertCanvas' }]);
    // The pen is taken: the next stroke can go onto it.
    expect(h.registry.isChecked('draw.pen', {})).toBe(true);
  });
});
