// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { BlockInfo, EditCommand, EditResult } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { PageNumberMenu, type NumberPart } from '../src/PageNumberMenu';

afterEach(cleanup);

const block = (key: string, name: string, gallery: string): BlockInfo => ({
  key,
  store: 'builtin',
  name,
  gallery,
  category: 'BlueOffice',
  description: '',
  behavior: 'p',
  text: '1',
});
const LIST = [
  block('builtin:1', 'Bottom', 'pgNumB'),
  block('builtin:2', 'Top', 'pgNumT'),
  block('builtin:3', 'Margin', 'pgNumMargins'),
];

function open() {
  const sent: EditCommand[] = [];
  const query = async (c: EditCommand) =>
    (c.cmd === 'buildingBlocks' ? { blocks: { list: LIST } } : {}) as unknown as EditResult;
  const run = async (c: EditCommand) => {
    sent.push(c);
    return {} as EditResult;
  };
  const onCurrent = vi.fn<(p: NumberPart[]) => void>();
  render(
    <div className="bo-root">
      <I18nextProvider i18n={createI18n('en-US')}>
        <PageNumberMenu
          label="Page Number"
          icon={null}
          disabled={false}
          run={run}
          query={query}
          page={1}
          actions={[{ id: 'insert.removePageNumbers', label: 'Remove', onSelect: () => undefined }]}
          onCurrent={onCurrent}
        />
      </I18nextProvider>
    </div>,
  );
  fireEvent.click(screen.getByTestId('page-number-gallery'));
  return { sent, onCurrent };
}
const place = (id: string) => document.querySelector<HTMLElement>(`[data-place="${id}"]`)!;

describe('PageNumberMenu', () => {
  it('has the four places, each with its own designs beside the menu', async () => {
    const { sent } = open();
    expect([...document.querySelectorAll('[data-place]')].map((e) => e.textContent)).toEqual([
      'Top of Page',
      'Bottom of Page',
      'Page Margins',
      'Current Position',
    ]);
    fireEvent.click(place('bottom'));
    await screen.findByTestId('block-gallery-pageNumber');
    const shown = () =>
      [...document.querySelectorAll<HTMLElement>('[data-block]')].map((e) => e.dataset.block);
    expect(shown()).toEqual(['Bottom']);
    // One category needs no heading.
    expect(document.querySelector('h4')).toBeNull();
    fireEvent.mouseEnter(place('margins'));
    await vi.waitFor(() => expect(shown()).toEqual(['Margin']));
    fireEvent.click(document.querySelector('[data-block]')!);
    await vi.waitFor(() => expect(sent).toHaveLength(2));
    // A number in a margin is in the header.
    expect(sent).toEqual([
      { cmd: 'insertBuildingBlock', key: 'builtin:3', page: 1 },
      { cmd: 'editHeaderFooter', page: 1, header: true },
    ]);
    expect(screen.queryByTestId('page-number-designs')).toBeNull();
  });

  it('is walked with the arrow keys and puts words and fields at the caret', async () => {
    const { onCurrent } = open();
    place('current').focus();
    fireEvent.keyDown(place('current'), { key: 'ArrowRight' });
    const designs = await screen.findByTestId('page-number-designs');
    expect(document.activeElement).toBe(designs.querySelector('button'));
    fireEvent.keyDown(document.activeElement!, { key: 'ArrowDown' });
    fireEvent.click(document.activeElement!);
    expect(onCurrent).toHaveBeenCalledWith([{ text: 'Page ' }, { field: 'PAGE' }]);
  });
});
