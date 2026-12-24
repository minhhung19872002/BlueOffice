// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { EditCommand, EditResult } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { describeFormat, FindReplaceDialog, nextMatch } from '../src/FindReplaceDialog';

afterEach(cleanup);

const i18n = createI18n('vi-VN');
const wrap = (n: ReactNode) => render(<I18nextProvider i18n={i18n}>{n}</I18nextProvider>);

const result = (patch: Partial<EditResult>): EditResult =>
  ({ rects: [], dirty: [], ...patch }) as EditResult;

function setup(tab: 'find' | 'replace' = 'replace') {
  const commands: EditCommand[] = [];
  const run = vi.fn(async (c: EditCommand) => {
    commands.push(c);
    if (c.cmd === 'find')
      return result({
        matches: [{ p: 0, start: 0, end: 3, ep: 1 }],
        ...(c.highlight ? { highlights: [{ page: 0, x: 1, y: 2, w: 3, h: 4 }] } : {}),
      });
    if (c.cmd === 'replaceAll') return result({ count: 2 });
    return result({});
  });
  const clear = vi.fn();
  const view = wrap(
    <FindReplaceDialog run={run} tab={tab} onClose={() => {}} onClearHighlights={clear} />,
  );
  const rerender = (next: 'find' | 'replace') =>
    view.rerender(
      <I18nextProvider i18n={i18n}>
        <FindReplaceDialog run={run} tab={next} onClose={() => {}} onClearHighlights={clear} />
      </I18nextProvider>,
    );
  return { commands, clear, view, rerender };
}

describe('Find and Replace', () => {
  it('sends wildcard options and inserts special characters', async () => {
    const { commands } = setup();
    fireEvent.click(screen.getByTestId('find-more'));
    fireEvent.change(screen.getByTestId('find-query'), { target: { value: '(<*>)' } });
    fireEvent.click(screen.getByTestId('find-wildcards'));
    // Wildcards switch off case / whole-word choices.
    expect((screen.getByTestId('find-matchCase') as HTMLInputElement).disabled).toBe(true);
    fireEvent.change(screen.getByTestId('find-special'), { target: { value: '^p' } });
    expect((screen.getByTestId('find-query') as HTMLInputElement).value).toBe('(<*>)^p');
    // "^&" is only offered for the replacement.
    const special = screen.getByTestId('find-special');
    expect(special.querySelector('option[value="^&"]')).toBeNull();
    fireEvent.focus(screen.getByTestId('find-replace'));
    fireEvent.change(special, { target: { value: '^&' } });
    expect((screen.getByTestId('find-replace') as HTMLInputElement).value).toBe('^&');
    fireEvent.click(screen.getByTestId('find-replace-all'));
    await waitFor(() =>
      expect(commands).toContainEqual({
        cmd: 'replaceAll',
        query: '(<*>)^p',
        options: { wildcards: true },
        with: '^&',
      }),
    );
    // Regular expressions and wildcards exclude each other.
    fireEvent.click(screen.getByTestId('find-regex'));
    expect((screen.getByTestId('find-wildcards') as HTMLInputElement).checked).toBe(false);
  });

  it('highlights all matches and clears them when toggled off or closed', async () => {
    const { commands, clear, view, rerender } = setup('find');
    fireEvent.change(screen.getByTestId('find-query'), { target: { value: 'hà' } });
    const btn = screen.getByTestId('find-highlight-all');
    fireEvent.click(btn);
    await waitFor(() =>
      expect(commands).toContainEqual({ cmd: 'find', query: 'hà', options: {}, highlight: true }),
    );
    await waitFor(() => expect(btn.getAttribute('aria-pressed')).toBe('true'));
    expect(screen.getByTestId('find-message').textContent).toBe('Đã tô sáng 1 kết quả');
    // Find next keeps the highlights fresh; a replace carries the query for group expansion.
    fireEvent.click(screen.getByTestId('find-next'));
    await waitFor(() =>
      expect(commands).toContainEqual({
        cmd: 'selectMatch',
        match: { p: 0, start: 0, end: 3, ep: 1 },
      }),
    );
    expect(commands.filter((c) => c.cmd === 'find' && c.highlight).length).toBe(2);
    rerender('replace');
    fireEvent.click(screen.getByTestId('find-replace-one'));
    await waitFor(() =>
      expect(commands).toContainEqual({
        cmd: 'replace',
        match: { p: 0, start: 0, end: 3, ep: 1 },
        with: '',
        query: 'hà',
        options: {},
      }),
    );
    rerender('find');
    fireEvent.click(screen.getByTestId('find-highlight-all'));
    expect(clear).toHaveBeenCalledTimes(1);
    view.unmount();
    expect(clear).toHaveBeenCalledTimes(2);
  });

  it('Enter finds the next match, Alt+letter reaches an option', async () => {
    const { commands } = setup();
    const q = screen.getByTestId('find-query');
    expect(document.activeElement).toBe(q);
    fireEvent.change(q, { target: { value: 'x' } });
    fireEvent.keyDown(q, { key: 'Enter' });
    await waitFor(() => expect(commands.some((c) => c.cmd === 'selectMatch')).toBe(true));
    fireEvent.click(screen.getByTestId('find-more'));
    // "Phân biệt &hoa thường".
    fireEvent.keyDown(q, { key: 'h', code: 'KeyH', altKey: true });
    expect((screen.getByTestId('find-matchCase') as HTMLInputElement).checked).toBe(true);
  });

  it('sends the formats to look for and to give', async () => {
    const { commands } = setup();
    fireEvent.click(screen.getByTestId('find-more'));
    fireEvent.click(screen.getByTestId('find-format'));
    fireEvent.change(await screen.findByTestId('find-format-bold'), { target: { value: 'true' } });
    fireEvent.click(screen.getByTestId('find-format-ok'));
    expect(screen.getByTestId('find-query-format').textContent).toContain('Đậm');
    fireEvent.focus(screen.getByTestId('find-replace'));
    fireEvent.click(screen.getByTestId('find-format'));
    fireEvent.change(await screen.findByTestId('find-format-size'), { target: { value: '28' } });
    fireEvent.click(screen.getByTestId('find-format-ok'));
    fireEvent.click(screen.getByTestId('find-replace-all'));
    await waitFor(() =>
      expect(commands).toContainEqual({
        cmd: 'replaceAll',
        query: '',
        options: {},
        with: '',
        format: { bold: true },
        replaceFormat: { size: 28 },
      }),
    );
  });

  it('starts at the caret and goes around the document', () => {
    const m = [0, 2, 4].map((p) => ({ p, start: 1, end: 3 }));
    expect(nextMatch(m, -1, { p: 2, o: 0 }, 'all')).toBe(1);
    expect(nextMatch(m, -1, { p: 2, o: 2 }, 'down')).toBe(2);
    expect(nextMatch(m, -1, { p: 2, o: 2 }, 'up')).toBe(0);
    expect(nextMatch(m, 2, null, 'down')).toBe(0);
    expect(nextMatch(m, 0, null, 'up')).toBe(2);
    expect(nextMatch([], -1, null, 'all')).toBeNull();
  });

  it('describes a format', () => {
    const t = i18n.getFixedT('en-US') as unknown as Parameters<typeof describeFormat>[1];
    expect(describeFormat({ font: 'Arial', size: 28, bold: true, italic: false }, t)).toBe(
      'Font: Arial, 14 pt, Bold, Not Italic',
    );
  });
});
