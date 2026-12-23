// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { EditCommand, EditResult } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { BibliographyPanel, CitationPanel } from '../src/CitationMenus';
import { ARTISTIC_EFFECTS, ArtisticPanel, PictureSize, PositionPanel } from '../src/PictureFormat';

afterEach(cleanup);
const i18n = createI18n('en-US');
const wrap = (n: ReactNode) => render(<I18nextProvider i18n={i18n}>{n}</I18nextProvider>);
const at = (q: string) => document.querySelector(q) as HTMLButtonElement;

describe('Picture Format menus', () => {
  it('artistic effects are named and sent by their format name', () => {
    const send = vi.fn();
    wrap(<ArtisticPanel send={send} close={() => {}} />);
    expect(document.querySelectorAll('[data-artistic]').length).toBe(ARTISTIC_EFFECTS.length);
    expect(document.body.textContent).not.toContain('pictureStyles.');
    fireEvent.click(at('[data-artistic="Glass"]'));
    fireEvent.click(at('[data-artistic="none"]'));
    expect(send.mock.calls.map((c) => c[0].name)).toEqual(['artisticGlass', 'none']);
  });

  it('position: places for any picture, exact positions for a floating one', () => {
    const send = vi.fn();
    const { unmount } = wrap(<PositionPanel send={send} close={() => {}} />);
    expect(document.querySelectorAll('[data-place]').length).toBe(10);
    fireEvent.click(at('[data-place="br"]'));
    expect(send).toHaveBeenCalledWith({ cmd: 'picturePosition', position: 'br' });
    expect((screen.getByTestId('position-more') as HTMLButtonElement).disabled).toBe(true);
    unmount();
    const more = vi.fn();
    wrap(<PositionPanel send={send} close={() => {}} onMore={more} />);
    fireEvent.click(screen.getByTestId('position-more'));
    expect(more).toHaveBeenCalled();
  });

  it('a new width keeps the proportions', () => {
    const onResize = vi.fn();
    wrap(<PictureSize size={{ width: 144, height: 72 }} language="en-US" onResize={onResize} />);
    const box = screen.getByTestId('layout-pictureWidth') as HTMLInputElement;
    expect(box.value).toBe('2');
    fireEvent.change(box, { target: { value: '4' } });
    fireEvent.keyDown(box, { key: 'Enter' });
    expect(onResize).toHaveBeenCalledWith(288, 144);
  });
});

describe('citation menus', () => {
  const source = { kind: 'Book', cited: false, placeholder: false, preview: [], citation: '' };
  const query = (citation?: object) =>
    vi.fn(
      async () =>
        ({
          cite: {
            style: 'APA',
            hasBibliography: false,
            changed: 0,
            citation,
            sources: [
              { ...source, tag: 'An1', fields: { Title: 'Bridges' } },
              { ...source, tag: 'Bi2', fields: { Title: 'Roads' } },
            ],
          },
        }) as unknown as EditResult,
    );

  it('a source is cited with one click, or joins the citation at the caret', async () => {
    const run = vi.fn(async (_: EditCommand) => null);
    const props = { run, language: 'en-US', exec: vi.fn(), close: vi.fn() };
    const { unmount } = wrap(<CitationPanel {...props} query={query()} />);
    fireEvent.click((await screen.findAllByTestId('citation-source'))[1]!);
    expect(run.mock.calls[0]?.[0]).toMatchObject({
      cmd: 'citeInsert',
      citation: { items: [{ tag: 'Bi2' }] },
    });
    unmount();
    wrap(<CitationPanel {...props} query={query({ items: [{ tag: 'An1' }] })} />);
    const [first, second] = await screen.findAllByTestId('citation-source');
    fireEvent.click(first!);
    expect(run).toHaveBeenCalledTimes(1);
    fireEvent.click(second!);
    expect(run.mock.calls[1]?.[0]).toEqual({
      cmd: 'citeEdit',
      citation: { items: [{ tag: 'An1' }, { tag: 'Bi2' }] },
    });
    fireEvent.click(screen.getByTestId('citation-new-source'));
    expect(props.exec).toHaveBeenCalledWith('references.newSource');
  });

  it('the bibliography goes under the chosen heading', () => {
    const run = vi.fn(async (_: EditCommand) => null);
    wrap(<BibliographyPanel run={run} language="en-US" exec={() => {}} close={() => {}} />);
    fireEvent.click(screen.getByTestId('bibliography-worksCited'));
    fireEvent.click(screen.getByTestId('bibliography-none'));
    expect(run.mock.calls.map((c) => (c[0] as { heading?: string }).heading)).toEqual([
      'Works Cited',
      undefined,
    ]);
  });
});
