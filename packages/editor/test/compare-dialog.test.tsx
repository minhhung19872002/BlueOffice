// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { EditCommand, EditResult } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { baseOf, CompareDialog, SourceDocumentsPane, type CompareMode } from '../src/CompareDialog';

afterEach(cleanup);
const i18n = createI18n('en-US');
const wrap = (n: ReactNode) => render(<I18nextProvider i18n={i18n}>{n}</I18nextProvider>);
const press = (id: string) => fireEvent.click(screen.getByTestId(id));
const enabled = (id: string) => !(screen.getByTestId(id) as HTMLInputElement).disabled;

function show(mode: CompareMode) {
  const onApply = vi.fn();
  const files = ['one.docx', 'two.docx'].map((name) => ({ name, bytes: new Uint8Array() }));
  let n = 0;
  wrap(
    <CompareDialog
      mode={mode}
      openName="offer.docx"
      author="An"
      pickFile={() => Promise.resolve(files[n++] ?? null)}
      onApply={onApply}
      onClose={() => {}}
    />,
  );
  return { onApply, files };
}

const plain = { ignore: [], characters: false, originalAuthor: 'one' };

describe('compare documents', () => {
  it('shows the changes in a new document, the original or the revised one', async () => {
    const { onApply, files } = show('compare');
    expect(enabled('compare-ok')).toBe(false);
    press('compare-original-browse');
    await waitFor(() => expect(enabled('compare-ok')).toBe(true));
    press('compare-ok');
    const r = { mode: 'compare', original: files[0], revised: 'open', author: 'An', ...plain };
    expect(onApply).toHaveBeenLastCalledWith({ ...r, target: 'new' });
    expect(baseOf(onApply.mock.lastCall![0])).toBe('open');
    press('compare-more');
    press('compare-in-original');
    press('compare-ok');
    expect(baseOf(onApply.mock.lastCall![0])).toBe(files[0]);
    press('compare-in-revised');
    press('compare-swap');
    press('compare-ok');
    expect(onApply).toHaveBeenLastCalledWith({
      ...r,
      original: 'open',
      revised: files[0],
      target: 'revised',
    });
    expect(baseOf(onApply.mock.lastCall![0])).toBe(files[0]);
  });

  it('leaves out what is not to be compared', async () => {
    const { onApply } = show('compare');
    press('compare-original-browse');
    await waitFor(() => expect(enabled('compare-ok')).toBe(true));
    expect(screen.queryByTestId('compare-case')).toBeNull();
    press('compare-more');
    // Insertions and deletions are always compared.
    expect(enabled('compare-changes')).toBe(false);
    press('compare-case');
    press('compare-tables');
    press('compare-tables');
    press('compare-moves');
    press('compare-characters');
    press('compare-ok');
    expect(onApply.mock.calls[0]?.[0]).toMatchObject({
      ignore: ['case', 'moves'],
      characters: true,
    });
  });

  it('offers the recent documents and reads the chosen one', async () => {
    const onApply = vi.fn();
    const old = { name: 'old.docx', bytes: new Uint8Array([1]) };
    wrap(
      <CompareDialog
        mode="compare"
        openName="offer.docx"
        author="An"
        pickFile={() => Promise.resolve(null)}
        recent={[{ name: 'old.docx', read: () => Promise.resolve(old) }]}
        onApply={onApply}
        onClose={() => {}}
      />,
    );
    fireEvent.change(screen.getByTestId('compare-original'), { target: { value: 'recent0' } });
    await waitFor(() => expect(enabled('compare-ok')).toBe(true));
    press('compare-ok');
    expect(onApply.mock.calls[0]?.[0]).toMatchObject({ original: old, revised: 'open' });
  });

  it('takes two files, never one document twice', async () => {
    const { onApply, files } = show('combine');
    fireEvent.change(screen.getByTestId('compare-revised'), { target: { value: 'open' } });
    expect(enabled('compare-ok')).toBe(false);
    press('compare-original-browse');
    await waitFor(() => expect(enabled('compare-ok')).toBe(true));
    press('compare-revised-browse');
    await screen.findAllByText('two.docx');
    press('compare-ok');
    const sent = onApply.mock.lastCall![0];
    expect(sent).toMatchObject({ original: files[0], revised: files[1], target: 'new' });
    // Every file's unmarked changes go by its name until another label is typed.
    expect(sent).toMatchObject({ originalAuthor: 'one', author: 'two' });
    fireEvent.change(screen.getByTestId('compare-revised-author'), { target: { value: 'Minh' } });
    press('compare-ok');
    expect(onApply.mock.lastCall![0]).toMatchObject({ originalAuthor: 'one', author: 'Minh' });
    expect(baseOf(sent)).toBe(files[0]);
  });
});

describe('source documents', () => {
  beforeEach(() => {
    vi.stubGlobal(
      'IntersectionObserver',
      class {
        constructor(private seen: (e: { isIntersecting: boolean }[]) => void) {}
        observe() {
          this.seen([{ isIntersecting: true }]);
        }
        disconnect() {}
      },
    );
  });
  afterEach(() => vi.unstubAllGlobals());

  it('shows the pages before and after the changes', async () => {
    const asked: EditCommand[] = [];
    const query = (cmd: EditCommand) => {
      asked.push(cmd);
      return Promise.resolve({
        sourceDocument: { pages: 2, width: 595, height: 842, picture: 'AAAA' },
      } as EditResult);
    };
    wrap(<SourceDocumentsPane shown="both" query={query} version={1} />);
    await waitFor(() => expect(screen.getAllByRole('img')).toHaveLength(4));
    expect(asked).toContainEqual({ cmd: 'sourceDocument', revised: true, page: 1 });
    expect(asked).toHaveLength(4);
  });
});
