// @vitest-environment happy-dom
import type { SheetCommand, SheetHost, SlideMathState } from '@blueoffice/platform';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { EquationOverlay, useEquationInPlace, type EquationInPlace } from '../src/equationInPlace';

afterEach(cleanup);

const MATH: SlideMathState = {
  id: 2,
  index: 0,
  path: [],
  offset: 0,
  selected: false,
  text: false,
  linear: false,
  caret: [110, 60, 110, 72],
  rects: [],
  zone: { cx: 120, cy: 66, w: 20, h: 12, rot: 0 },
  placeholders: [],
};
type Sent = Extract<SheetCommand, { cmd: 'shapeMath' }>;

function setup(answers: Partial<Record<string, object>> = {}) {
  const sent: Sent[] = [];
  let n = 0;
  const undo = vi.fn(async () => true);
  const host = {
    undo,
    exec: async (cmd: Sent) => {
      sent.push(cmd);
      const own = answers[cmd.command.cmd];
      const typed = cmd.command.cmd === 'mathInsert';
      return {
        math: MATH,
        frame: [100, 50, 40, 32],
        caret: { index: 0, path: [], offset: ++n },
        changed: typed,
        typed,
        gone: false,
        ...own,
      };
    },
  } as unknown as SheetHost;
  const refresh = vi.fn(async () => {});
  const onGone = vi.fn();
  const onLeave = vi.fn();
  let api!: EquationInPlace;
  const fail = vi.fn();
  function Probe({ selected }: { selected: number | null }) {
    const e = useEquationInPlace({ host, sheet: 1, selected, refresh, fail, onGone });
    api = e;
    return e.shown ? (
      <EquationOverlay
        equation={e}
        shown={e.shown}
        box={{ left: 200, top: 100, width: 80, height: 64 }}
        scale={2}
        label="Equation"
        onLeave={onLeave}
        onShortcut={() => false}
      />
    ) : null;
  }
  const view = render(<Probe selected={3} />);
  return { sent, refresh, onGone, onLeave, undo, view, Probe, fail, api: () => api };
}

it('sends each key with the caret the one before left', async () => {
  const s = setup();
  await act(async () => void (await s.api().enter(3)));
  const keys = screen.getByRole<HTMLTextAreaElement>('textbox', { name: 'Equation' });
  expect(document.activeElement).toBe(keys);
  await act(async () => {
    for (const c of 'ab') fireEvent.input(keys, { target: { value: c } });
    await new Promise((r) => setTimeout(r));
  });
  expect(s.sent.map((c) => [c.command.cmd, c.caret?.offset, c.join])).toEqual([
    ['mathEnter', undefined, false],
    ['mathInsert', 1, false],
    ['mathInsert', 2, true],
  ]);
  expect(s.sent[1]).toMatchObject({ sheet: 1, index: 3 });
  expect(s.refresh).toHaveBeenCalledTimes(2);
});

it('draws the caret where the equation is and takes a click there', async () => {
  const s = setup();
  await act(async () => void (await s.api().enter(3)));
  const line = screen.getByTestId('sheet-math-caret');
  const layer = screen.getByTestId('sheet-math').parentElement!;
  // 10 pt right of the corner of the object, at 2 px a point.
  expect(parseFloat(layer.style.left) + Number(line.getAttribute('x1'))).toBe(220);
  const svg = screen.getByTestId('sheet-math');
  vi.spyOn(svg, 'getBoundingClientRect').mockReturnValue({ left: 0, top: 0 } as DOMRect);
  await act(async () => {
    fireEvent.pointerDown(screen.getByTestId('sheet-math-zone'), {
      button: 0,
      clientX: 240,
      clientY: 130,
    });
    await new Promise((r) => setTimeout(r));
  });
  expect(s.sent[1]!.command).toEqual({ cmd: 'mathEnter', at: [20, 15] });
});

it('leaves an empty equation when another object is chosen', async () => {
  const s = setup({ mathMove: { math: null, caret: null, changed: true, gone: true } });
  await act(async () => void (await s.api().enter(3)));
  await act(async () => {
    s.view.rerender(<s.Probe selected={null} />);
    await new Promise((r) => setTimeout(r));
  });
  expect(screen.queryByTestId('sheet-math')).toBeNull();
  expect(s.sent[1]!.command).toEqual({ cmd: 'mathMove', motion: 'exit' });
  expect(s.onGone).toHaveBeenCalled();
});

it('undoes and stays in the equation', async () => {
  const s = setup();
  await act(async () => void (await s.api().enter(3)));
  await act(async () => void (await s.api().run({ cmd: 'undo' })));
  expect(s.undo).toHaveBeenCalled();
  expect(s.sent[1]!.command).toEqual({ cmd: 'mathLatex', on: false });
  expect(screen.getByTestId('sheet-math')).toBeTruthy();
});
