// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type {
  CommentInfo,
  EditCommand,
  EditResult,
  ReviewState,
  RevisionItem,
} from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { BalloonThread } from '../src/BalloonThread';
import { goToRevision } from '../src/goToRevision';

afterEach(cleanup);
const i18n = createI18n('en-US');

const comment = (id: number, text: string, parent: number | null = null): CommentInfo => ({
  id,
  author: 'An',
  initials: null,
  date: null,
  text,
  done: false,
  parent,
  start: { p: 0, o: 0 },
  end: { p: 0, o: 3 },
  quote: '',
});

describe('comment thread of a balloon', () => {
  const setup = (comments: CommentInfo[], id = 1) => {
    const sent: EditCommand[] = [];
    const onClose = vi.fn();
    const run = async (c: EditCommand) => {
      sent.push(c);
      return {} as EditResult;
    };
    const ui = (list: CommentInfo[]) => (
      <I18nextProvider i18n={i18n}>
        <BalloonThread
          at={{ id, left: 5000, top: 10 }}
          review={{ comments: list, revisions: [] } as unknown as ReviewState}
          run={run}
          language="en-US"
          onClose={onClose}
        />
      </I18nextProvider>
    );
    const r = render(ui(comments));
    return { sent, onClose, update: (l: CommentInfo[]) => r.rerender(ui(l)) };
  };

  it('shows the whole thread and replies to its first comment', async () => {
    const { sent } = setup([comment(1, 'first'), comment(2, 'answer', 1), comment(3, 'else')], 2);
    expect(screen.getAllByTestId('comment-text').map((e) => e.textContent)).toEqual([
      'first',
      'answer',
    ]);
    // Inside the window although the balloon is beyond its edge.
    const left = Number.parseFloat(screen.getByTestId('balloon-thread').style.left);
    expect(left).toBeLessThan(window.innerWidth);
    const input = screen.getByTestId('comment-reply-input');
    input.focus();
    fireEvent.change(input, { target: { value: 'done' } });
    fireEvent.keyDown(input, { key: 'Enter', ctrlKey: true });
    await waitFor(() => expect(sent).toHaveLength(1));
    expect(sent[0]).toMatchObject({ cmd: 'replyComment', id: 1, text: 'done' });
    // The box closes; the keyboard stays in the thread (Escape still closes it).
    await waitFor(() => expect(screen.queryByTestId('comment-reply-input')).toBeNull());
    expect(document.activeElement).toBe(screen.getByTestId('comment-reply-button'));
  });

  it('closes with Escape, a press elsewhere, and when the comment is gone', () => {
    const { onClose, update } = setup([comment(1, 'first')]);
    fireEvent.keyDown(screen.getByTestId('comment-resolve'), { key: 'Escape' });
    expect(onClose).toHaveBeenLastCalledWith(true);
    fireEvent.pointerDown(document.body);
    expect(onClose).toHaveBeenLastCalledWith(false);
    onClose.mockClear();
    update([]);
    expect(onClose).toHaveBeenCalledWith(true);
  });
});

describe('going to a change from its balloon', () => {
  const r = (story?: RevisionItem['story']) =>
    ({ id: 1, start: { p: 0, o: 1 }, end: { p: 0, o: 4 }, story }) as RevisionItem;
  const steps = async (story?: RevisionItem['story']) => {
    const out: string[] = [];
    await goToRevision(r(story), 2, async (c) => {
      out.push(c.cmd === 'editHeaderFooter' ? `${c.cmd}:${c.page}:${c.header}` : c.cmd);
    });
    return out;
  };
  it('opens the header, footer or note it is in first', async () => {
    expect(await steps()).toEqual(['setSelection']);
    expect(await steps({ kind: 'footer', section: 0, variant: 'default' })).toEqual([
      'editHeaderFooter:2:false',
      'setSelection',
    ]);
    expect(await steps({ kind: 'endnote', id: 4 })).toEqual(['editNote', 'setSelection']);
  });
});
