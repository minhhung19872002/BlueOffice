// @vitest-environment happy-dom
import { CommandRegistry } from '@blueoffice/editor';
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { SlideCommand, SlideEditResult, SlideThreadInfo } from '@blueoffice/platform';
import { resolveMenu, SLIDE_MENUS } from '@blueoffice/ui';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import type { ReactElement } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  CommentMarkers,
  currentThread,
  registerCommentTools,
  stepComment,
  type CommentTools,
} from '../src/commentTools';
import {
  DrawLayer,
  LINE_TILES,
  ShapeLibrary,
  recentShapes,
  registerShapeLibrary,
  shapeCommand,
  straight,
  type LineTool,
} from '../src/shapeLibrary';
import { withPasteOptions, withSubmenus } from '../src/slideMenus';
import { GRID_DEFAULT, ViewDialogs, gridMove, windowItems, type ViewTools } from '../src/viewTools';

beforeEach(() => localStorage.clear());
afterEach(cleanup);
const i18n = createI18n('en-US');
const t = i18n.t.bind(i18n) as unknown as (k: string, o?: Record<string, unknown>) => string;
const show = (el: ReactElement) => render(<I18nextProvider i18n={i18n}>{el}</I18nextProvider>);

describe('View', () => {
  const dialogs = (dialog: 'zoom' | 'grid') => {
    const tools: ViewTools = {
      grid: GRID_DEFAULT,
      setGrid: vi.fn(),
      showGuides: false,
      setShowGuides: vi.fn(),
      guides: null,
      setGuides: vi.fn(),
      dialog,
      setDialog: vi.fn(),
    };
    const [onZoom, toggle] = [vi.fn(), vi.fn()];
    show(
      <ViewDialogs
        tools={tools}
        zoom={{ set: null, shown: 0.62 }}
        onZoom={onZoom}
        aids={{ ruler: false, grid: false, guides: false }}
        toggle={toggle}
      />,
    );
    return { tools, onZoom, toggle };
  };

  it('Zoom: fit, a preset, a percentage', () => {
    const { onZoom, tools } = dialogs('zoom');
    expect((screen.getByTestId('slide-zoom-fit') as HTMLInputElement).checked).toBe(true);
    fireEvent.click(screen.getByTestId('slide-zoom-200'));
    fireEvent.click(screen.getByTestId('view-dialog-ok'));
    expect(onZoom).toHaveBeenCalledWith(2);
    expect(tools.setDialog).toHaveBeenCalledWith(null);
  });

  it('Grid and Guides: spacing, snapping, what is shown', () => {
    const { tools, toggle } = dialogs('grid');
    fireEvent.click(screen.getByTestId('grid-snap'));
    fireEvent.change(screen.getByTestId('grid-spacing'), { target: { value: '4' } });
    fireEvent.click(screen.getByTestId('grid-show'));
    fireEvent.click(screen.getByTestId('view-dialog-ok'));
    expect(tools.setGrid).toHaveBeenCalledWith({ snap: false, spacing: 18, smart: true }, false);
    expect(toggle.mock.calls).toEqual([['grid']]);
  });

  it('a move ends on the grid and stays on its axis', () => {
    expect(gridMove({ x: 10, y: 10 }, { dx: 9, dy: 0 }, 6)).toEqual({ dx: 8, dy: 0 });
  });

  it('Switch Windows numbers the windows', () => {
    const switchTo = vi.fn();
    const items = windowItems(
      { peers: [{ id: 'b', title: '' }] as never, switchTo },
      'A.pptx',
      'Untitled',
    );
    expect(items.map((i) => [i.label, i.checked])).toEqual([
      ['1 A.pptx', true],
      ['2 Untitled', false],
    ]);
    items[1]!.onSelect();
    expect(switchTo).toHaveBeenCalledWith('b');
  });
});

describe('Review › Comments', () => {
  const list = [
    { slide: 0, id: 'a' },
    { slide: 2, id: 'b' },
    { slide: 2, id: 'c' },
  ];
  it('Next and Previous go through the deck and round its end', () => {
    expect(stepComment(list, { slide: 2, id: 'b' }, false)?.id).toBe('c');
    expect(stepComment(list, { slide: 2, id: 'c' }, false)?.id).toBe('a');
    expect(stepComment(list, { slide: 0, id: 'a' }, true)?.id).toBe('c');
    expect(stepComment(list, { slide: 1, id: null }, false)?.id).toBe('b');
    expect(stepComment(list, { slide: 1, id: null }, true)?.id).toBe('a');
    expect(stepComment([], { slide: 0, id: null }, true)).toBeNull();
  });

  const threads = [
    { id: 'a', done: false, comments: [{ author: 'An', text: 'Hi' }], pos: [10, 20] },
  ] as unknown as SlideThreadInfo[];

  it('commands act on the chosen thread', async () => {
    const run = vi.fn(async (_: SlideCommand) => null);
    const [goTo, openPane] = [vi.fn(), vi.fn()];
    const tools: CommentTools = {
      active: null,
      setActive: vi.fn(),
      markup: true,
      setMarkup: vi.fn(),
    };
    const reg = new CommandRegistry<{
      hasDeck: boolean;
      hasComments?: boolean;
      deckComments?: boolean;
    }>();
    registerCommentTools(reg, tools, {
      last: () => ({ slide: 0, comments: threads }) as unknown as SlideEditResult,
      run,
      query: async () => ({ commentList: list }) as unknown as SlideEditResult,
      goTo,
      openPane,
    });
    const s = { hasDeck: true, hasComments: true, deckComments: true };
    expect(reg.isEnabled('review.nextComment', { hasDeck: true })).toBe(false);
    expect(reg.isEnabled('review.deleteComment', { hasDeck: true })).toBe(false);
    await reg.execute('review.deleteComment', s);
    await reg.execute('review.deleteAllComments', s);
    expect(run.mock.calls.map((c) => c[0])).toEqual([
      { cmd: 'deleteComment', id: 'a' },
      { cmd: 'deleteComments', deck: true },
    ]);
    await reg.execute('review.previousComment', s);
    expect(tools.setActive).toHaveBeenLastCalledWith('a');
    expect(goTo).not.toHaveBeenCalled();
    expect(openPane).toHaveBeenCalled();
    expect(currentThread(threads, 'x')).toBe('a');
  });

  it('a marker names its comment', () => {
    const onPick = vi.fn();
    show(<CommentMarkers threads={threads} edit={null} scale={2} active="a" onPick={onPick} />);
    const m = screen.getByRole('button', { name: 'Comment by An: Hi' });
    expect(m.style.left).toBe('20px');
    expect(m.getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(m);
    expect(onPick).toHaveBeenCalledWith('a');
  });
});

describe('Insert › Shapes', () => {
  it('registers every preset and remembers what was used', async () => {
    const reg = new CommandRegistry<{ hasDeck: boolean }>();
    const [shape, line] = [vi.fn(), vi.fn()];
    registerShapeLibrary(reg, shape, line, {});
    await reg.execute('insert.shape.cloud', { hasDeck: true });
    await reg.execute('insert.line.elbowArrow', { hasDeck: true });
    expect(shape).toHaveBeenCalledWith('cloud');
    expect(line).toHaveBeenCalledWith({
      kind: 'line',
      preset: 'bentConnector3',
      head: false,
      tail: true,
    });
    expect(recentShapes()).toEqual(['insert.line.elbowArrow', 'insert.shape.cloud']);
    const exec = vi.fn();
    show(<ShapeLibrary t={t} label="Shapes" exec={exec} close={vi.fn()} />);
    const tiles = document.querySelectorAll('[data-command]');
    expect(tiles.length).toBeGreaterThan(150);
    expect(tiles[0]!.getAttribute('data-command')).toBe('insert.line.elbowArrow');
    for (const b of tiles) expect(b.getAttribute('aria-label')).not.toMatch(/\w\.\w/);
    fireEvent.click(document.querySelector('[data-command="insert.shape.heart"]')!);
    expect(exec).toHaveBeenCalledWith('insert.shape.heart');
    expect(shapeCommand('rect')).toBe('insert.rect');
  });

  const layer = (tool: LineTool) => {
    const onDone = vi.fn();
    show(
      <DrawLayer
        tool={tool}
        slide={{ width: 960, height: 540 }}
        width={960}
        label="Draw"
        onDone={onDone}
      />,
    );
    const el = screen.getByTestId('draw-layer');
    el.getBoundingClientRect = () => ({ left: 0, top: 0, width: 960, height: 540 }) as DOMRect;
    const at = (x: number, y: number) => ({ clientX: x, clientY: y, button: 0, pointerId: 1 });
    return {
      onDone,
      down: (x: number, y: number) => fireEvent.pointerDown(el, at(x, y)),
      move: (x: number, y: number) => fireEvent.pointerMove(el, at(x, y)),
      up: (x: number, y: number) => fireEvent.pointerUp(el, at(x, y)),
    };
  };

  it('a line goes from the press to the release', () => {
    const l = layer(LINE_TILES[1]!.tool);
    l.down(10, 10);
    l.move(100, 50);
    l.up(100, 50);
    expect(l.onDone).toHaveBeenCalledWith({
      cmd: 'insertLine',
      preset: 'straightConnector1',
      from: [10, 10],
      to: [100, 50],
      head: false,
      tail: true,
      tolerance: 10,
    });
  });

  it('a freeform is closed on its first point', () => {
    const l = layer({ kind: 'path', mode: 'freeform' });
    for (const [x, y] of [
      [10, 10],
      [100, 10],
      [100, 100],
      [12, 11],
    ] as const) {
      l.down(x, y);
      l.up(x, y);
    }
    expect(l.onDone).toHaveBeenCalledWith({
      cmd: 'insertFreeform',
      points: [
        [10, 10],
        [100, 10],
        [100, 100],
      ],
      closed: true,
      smooth: false,
    });
  });

  it('Enter ends an outline, Shift keeps to 15 degree steps', () => {
    const l = layer({ kind: 'path', mode: 'curve' });
    l.down(10, 10);
    l.up(10, 10);
    l.down(60, 40);
    l.up(60, 40);
    fireEvent.keyDown(window, { key: 'Enter' });
    expect(l.onDone.mock.calls[0]![0]).toMatchObject({
      points: [
        [10, 10],
        [60, 40],
      ],
      smooth: true,
    });
    expect(straight([0, 0], [10, 1])[1]).toBeCloseTo(0);
  });
});

describe('context menus', () => {
  const entry = (id: string) => ({ id, label: id, onSelect: () => undefined });
  it('Layout opens a submenu, Paste shows its options as pictures', () => {
    const onPick = vi.fn();
    const lookup = withSubmenus(entry, {
      name: (id) => id,
      layout: {
        label: 'Layout',
        items: [{ id: 'design.layout.0', label: 'Title', onSelect: () => undefined }],
      },
    });
    const menu = withPasteOptions(
      resolveMenu(SLIDE_MENUS.canvas, lookup),
      { choices: ['theme', 'keep'], clip: null },
      { heading: 'Paste Options', name: (c) => c, icon: () => null, onPick },
    ).filter((l) => 'id' in l);
    const of = (id: string) =>
      menu.find((l) => 'id' in l && l.id === id) as {
        submenu?: { label: string }[];
        tile?: boolean;
        onSelect: () => void;
      };
    expect(of('slide.layout').submenu!.map((l) => l.label)).toEqual(['Title']);
    expect(of('edit.paste')).toBeUndefined();
    expect(of('paste.keep').tile).toBe(true);
    of('paste.keep').onSelect();
    expect(onPick).toHaveBeenCalledWith('keep');
    expect(of('view.gridSettings')).toBeTruthy();
  });
  it('order and group open menus of their commands, greyed when none can run', () => {
    const lookup = withSubmenus(
      (id) => ({ ...entry(id), enabled: !/group|regroup|smartart/.test(id) }),
      {
        name: (id) => `name of ${id}`,
        layout: null,
      },
    );
    const front = lookup('menu.front')!;
    expect(front.label).toBe('name of menu.front');
    expect(front.submenu!.map((l) => 'id' in l && l.id)).toEqual([
      'arrange.front',
      'arrange.forward',
    ]);
    expect(lookup('menu.group')!.enabled).toBe(false);
    // About some objects only: not shown greyed on the others.
    expect(lookup('smartart.edit')).toBeUndefined();
    expect(lookup('insert.link')).toBeTruthy();
  });
  it('without a copy or a layout the entries are left out', () => {
    const lookup = withSubmenus(entry, {
      name: (id) => id,
      layout: null,
    });
    expect(lookup('slide.layout')).toBeUndefined();
    const lines = [entry('edit.paste')];
    const x = { heading: '', name: (c: string) => c, icon: () => null, onPick: vi.fn() };
    expect(withPasteOptions(lines, { choices: [], clip: null }, x)).toEqual(lines);
  });
});
