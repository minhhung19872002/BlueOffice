// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { DrawingPoints, EditCommand, EditResult } from '@blueoffice/platform';
import { act } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { EditPointsOverlay, arrowStep, segmentsAt } from '../src/shapeFormat/EditPoints';

const square: DrawingPoints = {
  page: 0,
  paths: [
    {
      points: (
        [
          [10, 10],
          [50, 10],
          [50, 40],
          [10, 40],
        ] as const
      ).map(([x, y]) => ({ x, y, kind: 'corner', handles: [null, null] })),
      segments: [
        { curved: false, mid: [30, 10] },
        { curved: false, mid: [50, 25] },
        { curved: false, mid: [30, 40] },
        { curved: false, mid: [10, 25] },
      ],
      d: 'M10 10L50 10L50 40L10 40Z',
    },
  ],
};

const i18n = createI18n('en-US');
let mounted: Root | null = null;
beforeAll(() => {
  (globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;
});
beforeEach(() => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'requestAnimationFrame'] });
});
afterEach(() => {
  act(() => mounted?.unmount());
  mounted = null;
  document.body.innerHTML = '';
  vi.useRealTimers();
});

async function open(of: 'outline' | 'wrap' = 'outline', points: DrawingPoints | null = square) {
  const ran: EditCommand[] = [];
  const asked: EditCommand[] = [];
  const exit = vi.fn();
  const history = vi.fn();
  const answer = (r: object) => Promise.resolve(r as EditResult);
  const query = (c: EditCommand) => {
    asked.push(c);
    return answer({ drawingPoints: points });
  };
  mounted = createRoot(document.body.appendChild(document.createElement('div')));
  await act(async () => {
    mounted?.render(
      <I18nextProvider i18n={i18n}>
        <EditPointsOverlay
          of={of}
          query={query}
          run={(c) => {
            ran.push(c);
            return answer({});
          }}
          boxOnScreen={(b) => ({ left: 100, top: 200, width: b.w * 2, height: b.h * 2 })}
          viewport={() => new DOMRect(0, 0, 800, 600)}
          edit={null}
          onHistory={history}
          onError={() => undefined}
          onExit={exit}
        />
      </I18nextProvider>,
    );
  });
  await act(async () => vi.advanceTimersByTime(30));
  return { ran, asked, exit, history };
}
const dots = () => [...document.querySelectorAll<HTMLElement>('[data-testid="edit-point"]')];
const press = (el: Element, init: KeyboardEventInit) =>
  act(async () => {
    el.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, cancelable: true, ...init }));
  });

describe('Edit Points', () => {
  it('shows named points over the page, the first with the focus', async () => {
    await open();
    expect(dots()).toHaveLength(4);
    expect(dots()[2]?.style.left).toBe('200px');
    expect(dots()[2]?.style.top).toBe('280px');
    expect(dots()[2]?.getAttribute('aria-label')).toBe('Point 3 of 4');
    expect(document.activeElement).toBe(dots()[0]);
  });

  it('arrow keys pressed one after another make one change', async () => {
    const { ran, asked } = await open();
    const p = dots()[1]!;
    await press(p, { key: 'ArrowRight' });
    await press(p, { key: 'ArrowDown', shiftKey: true });
    expect(ran).toHaveLength(0);
    // Shown at once.
    expect(asked.at(-1)).toMatchObject({ cmd: 'drawingPoints', edit: { kind: 'move', point: 1 } });
    await act(async () => vi.advanceTimersByTime(500));
    expect(ran).toEqual([
      {
        cmd: 'editDrawingPoint',
        of: 'outline',
        edit: { kind: 'move', path: 0, point: 1, x: 51, y: 20 },
      },
    ]);
  });

  it('Insert adds halfway to the next point, Delete removes, Esc ends', async () => {
    const { ran, exit, history } = await open();
    await press(dots()[1]!, { key: 'Insert' });
    expect(ran.at(-1)).toMatchObject({ edit: { kind: 'add', x: 50, y: 25 } });
    await press(dots()[3]!, { key: 'Delete' });
    expect(ran.at(-1)).toMatchObject({ edit: { kind: 'delete', path: 0, point: 3 } });
    await press(dots()[0]!, { key: 'z', ctrlKey: true });
    expect(history).toHaveBeenCalledWith('undo');
    await press(dots()[0]!, { key: 'Escape' });
    expect(exit).toHaveBeenCalled();
  });

  it('the menu of a point bends an outline, not a wrap polygon', async () => {
    const { ran } = await open();
    await press(dots()[0]!, { key: 'Enter' });
    const item = document.querySelector<HTMLElement>('[data-menu-command="points.curve.after"]');
    await act(async () => item?.click());
    expect(ran.at(-1)).toMatchObject({ edit: { kind: 'segment', segment: 0, curved: true } });
    act(() => mounted?.unmount());
    document.body.innerHTML = '';
    await open('wrap');
    await press(dots()[0]!, { key: 'Enter' });
    expect(document.querySelector('[data-menu-command="points.delete"]')).not.toBeNull();
    expect(document.querySelector('[data-menu-command="points.smooth"]')).toBeNull();
  });

  it('ends when the selection has no points', async () => {
    const { exit } = await open('outline', null);
    expect(exit).toHaveBeenCalled();
  });
});

it('steps and neighbours', () => {
  expect(arrowStep({ key: 'ArrowUp', shiftKey: false, ctrlKey: true })).toEqual([0, -0.25]);
  expect(arrowStep({ key: 'a', shiftKey: false, ctrlKey: false })).toBeNull();
  expect(segmentsAt(square, { path: 0, point: 0 })).toEqual({ before: 3, after: 0 });
  const open: DrawingPoints = {
    ...square,
    paths: square.paths.map((p) => ({ ...p, segments: p.segments.slice(0, 3) })),
  };
  expect(segmentsAt(open, { path: 0, point: 0 })).toEqual({ before: undefined, after: 0 });
  expect(segmentsAt(open, { path: 0, point: 3 })).toEqual({ before: 2, after: undefined });
});
