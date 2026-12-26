// @vitest-environment happy-dom
import { useState } from 'react';
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import type { SlideEditResult, SlideTextEdit } from '@blueoffice/platform';
import type { SlideController } from '../src/controller';
import { HeldKeys } from '../src/heldKeys';
import { TextEditor } from '../src/SlideOverlay';

afterEach(cleanup);

const rect = { cx: 50, cy: 20, w: 100, h: 40, rot: 0 };
const answer = (text: string, rev: number): SlideTextEdit => ({
  id: 7,
  start: text.length,
  end: text.length,
  caret: null,
  rects: [],
  rect,
  text,
  rev,
});

it('an answer with a correction drawn after the next key does not take that key away', async () => {
  const waiting: ((te: SlideTextEdit) => void)[] = [];
  const run = vi.fn((cmd: { cmd: string }) =>
    cmd.cmd === 'setText'
      ? new Promise<SlideEditResult>((done) => {
          waiting.push((textEdit) => done({ textEdit } as SlideEditResult));
        })
      : Promise.resolve(null),
  );
  const controller = { run, last: null } as unknown as SlideController;
  const view = (textEdit: SlideTextEdit) => (
    <TextEditor
      editing={{ id: 7, rect, text: '', size: 18 } as Parameters<typeof TextEditor>[0]['editing']}
      textEdit={textEdit}
      hitSeq={0}
      held={new HeldKeys()}
      scale={1}
      label="text"
      controller={controller}
      onExit={() => undefined}
      list={null}
    />
  );
  const { rerender } = render(view(answer('', 0)));
  const ta = screen.getByTestId<HTMLTextAreaElement>('slide-text-editor');
  const type = (text: string) => fireEvent.input(ta, { target: { value: text } });
  const reply = (i: number, te: SlideTextEdit) => act(async () => waiting[i]!(te));

  type('"');
  type('"w');
  // The quote was corrected, but `w` is still on its way.
  await reply(0, answer('“', 1));
  expect(ta.value).toBe('"w');
  await reply(1, answer('“w', 1));
  expect(ta.value).toBe('“w');
  // The first answer is drawn only now.
  rerender(view(answer('“', 1)));
  expect(ta.value).toBe('“w');
  rerender(view(answer('“w', 1)));
  expect(ta.value).toBe('“w');
});

it('keys typed after Tab in a table, before the next cell is open, go into that cell', async () => {
  const moves: (() => void)[] = [];
  const texts: string[][] = [['', '', '']];
  let at = 0;
  const run = vi.fn((cmd: { cmd: string; text?: string; cell?: [number, number] }) => {
    if (cmd.cmd === 'setText') texts[0]![cmd.cell![1]] = cmd.text!;
    if (cmd.cmd !== 'cellNext') return Promise.resolve(null);
    return new Promise<SlideEditResult>((done) => {
      moves.push(() => {
        at += 1;
        const textEdit = { ...answer(texts[0]![at]!, 0), cell: [0, at] };
        done({ textEdit } as unknown as SlideEditResult);
      });
    });
  });
  const controller = { run, last: null } as unknown as SlideController;
  const held = new HeldKeys();
  type Editing = Parameters<typeof TextEditor>[0]['editing'];
  const Table = () => {
    const [cell, setCell] = useState<[number, number]>([0, 0]);
    return (
      <TextEditor
        key={cell.join()}
        editing={{ id: 7, rect, text: '', size: 18, cell } as Editing}
        textEdit={undefined}
        hitSeq={0}
        held={held}
        scale={1}
        label="text"
        controller={controller}
        onExit={() => undefined}
        onCell={(te) => setCell(te.cell as [number, number])}
        list={null}
      />
    );
  };
  render(<Table />);
  const ta = () => screen.getByTestId<HTMLTextAreaElement>('slide-text-editor');
  fireEvent.input(ta(), { target: { value: 'A' } });
  // All of it before the engine has answered the first Tab.
  for (const key of ['Tab', 'B', '1', 'Tab', 'C']) fireEvent.keyDown(ta(), { key });
  expect(ta().value).toBe('A');
  await act(async () => moves[0]!());
  expect(ta().value).toBe('B1');
  await act(async () => moves[1]!());
  expect(ta().value).toBe('C');
  expect(texts).toEqual([['A', 'B1', 'C']]);
});
