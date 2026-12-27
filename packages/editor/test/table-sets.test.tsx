// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { EditCommand, EditResult } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { formsOf, PasteSpecialDialog } from '../src/PasteSpecialDialog';
import { markedLook, TableStyleGallery, TableStyleHost } from '../src/TableSets';
import { DEFAULT_LOOK_OPTIONS } from '../src/TableStyles';

afterEach(cleanup);
const i18n = createI18n('en-US');
const styleMgr = {
  others: [
    { id: 'TableNormal', name: 'Normal Table', type: 'table' },
    { id: 'BluestarGridBlue', name: 'Bluestar Grid Blue', type: 'table' },
    { id: 'Prices', name: 'Prices', type: 'table' },
    { id: 'L1', name: 'List', type: 'numbering' },
  ],
};
const answer = (r: object) => Promise.resolve(r as EditResult);

describe('table style gallery', () => {
  it('shows the document styles and gives presets and commands', async () => {
    const onPick = vi.fn();
    const onDialog = vi.fn();
    render(
      <I18nextProvider i18n={i18n}>
        <TableStyleGallery
          basic={[{ id: 'grid', label: 'Grid', preview: null }]}
          current="grid"
          options={DEFAULT_LOOK_OPTIONS}
          query={() => answer({ styleMgr })}
          onPick={onPick}
          onDialog={onDialog}
        />
      </I18nextProvider>,
    );
    fireEvent.click(await screen.findByRole('menuitemradio', { name: 'Prices' }));
    expect(onPick).toHaveBeenLastCalledWith('style:Prices');
    expect(screen.queryByRole('menuitemradio', { name: 'Bluestar Grid Blue' })).toBeNull();
    expect(screen.getByRole('menuitemradio', { name: 'Grid' }).getAttribute('aria-checked')).toBe(
      'true',
    );
    fireEvent.click(screen.getByTestId('table-style-clear'));
    expect(onPick).toHaveBeenLastCalledWith('clear');
    // A table without a style has none to modify.
    expect(screen.getByTestId<HTMLButtonElement>('table-style-modify').disabled).toBe(true);
    fireEvent.click(screen.getByTestId('table-style-new'));
    expect(onDialog).toHaveBeenCalledWith('new');
  });

  it('marks the style of the table, also one of the file, and nothing without a style', async () => {
    expect(markedLook('BluestarGridBlue', 'gridBlue')).toBe('gridBlue');
    expect(markedLook(undefined, '')).toBe('');
    render(
      <I18nextProvider i18n={i18n}>
        <TableStyleGallery
          basic={[{ id: 'grid', label: 'Grid', preview: null }]}
          current={markedLook('Prices', undefined)}
          style="Prices"
          options={DEFAULT_LOOK_OPTIONS}
          query={() => answer({ styleMgr })}
          onPick={vi.fn()}
          onDialog={vi.fn()}
        />
      </I18nextProvider>,
    );
    const own = await screen.findByRole('menuitemradio', { name: 'Prices' });
    expect(own.getAttribute('aria-checked')).toBe('true');
    expect(document.querySelectorAll('[aria-checked="true"]')).toHaveLength(1);
  });

  it('makes a new style with a name', async () => {
    const run = vi.fn((_: EditCommand) => answer({}));
    const onClose = vi.fn();
    render(
      <I18nextProvider i18n={i18n}>
        <TableStyleHost
          which="new"
          from="Prices"
          query={() => answer({ styleMgr })}
          run={run}
          onClose={onClose}
        />
      </I18nextProvider>,
    );
    const name = await screen.findByTestId('table-style-name');
    const ok = screen.getByTestId<HTMLButtonElement>('table-style-ok');
    expect(ok.disabled).toBe(true);
    fireEvent.change(name, { target: { value: ' Totals ' } });
    fireEvent.click(ok);
    expect(run).toHaveBeenCalledWith({
      cmd: 'tableStyleNew',
      name: 'Totals',
      from: 'Prices',
      parts: [],
    });
    await vi.waitFor(() => expect(onClose).toHaveBeenCalled());
  });
});

describe('paste special', () => {
  it('offers what the clipboard holds', () => {
    const clip = { text: 'https://example.com', html: '', internal: '' };
    expect(formsOf(clip)).toEqual(['text', 'link']);
    expect(formsOf({ ...clip, text: 'a b', html: '<b>a b</b>', png: 'x' })).toEqual([
      'html',
      'merge',
      'text',
      'picture',
    ]);
    const onPaste = vi.fn();
    render(
      <I18nextProvider i18n={i18n}>
        <PasteSpecialDialog clip={clip} onPaste={onPaste} onClose={vi.fn()} />
      </I18nextProvider>,
    );
    fireEvent.change(screen.getByTestId('paste-special-as'), { target: { value: 'link' } });
    fireEvent.click(screen.getByTestId('paste-special-ok'));
    expect(onPaste).toHaveBeenCalledWith('link');
  });
});
