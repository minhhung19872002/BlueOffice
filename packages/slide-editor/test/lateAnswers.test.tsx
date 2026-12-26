// @vitest-environment happy-dom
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
