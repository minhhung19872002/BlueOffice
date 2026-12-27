// @vitest-environment happy-dom
import type { SlideCommand, SlideEditResult } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { PasteMenu, TextBoxMenu } from '../src/homeMenus';
import { LayoutGallery } from '../src/layoutGallery';
import { soundExtension } from '../src/recordAudio';
import {
  insertTab,
  reviewTab,
  shapesGallery,
  type CommandItem,
  type RibbonContext,
} from '../src/ribbonTabs';

afterEach(cleanup);

const item: CommandItem = (id, label, icon, size = 'large', checked) => ({
  id,
  label,
  icon,
  size,
  checked,
  onSelect: () => undefined,
});

const context = (over: Partial<RibbonContext> = {}): RibbonContext => ({
  t: (k) => k,
  item,
  state: { hasDeck: true, hasText: true, hasSelection: true } as RibbonContext['state'],
  edit: null,
  run: vi.fn<(cmd: SlideCommand) => void>(),
  exec: vi.fn(),
  slides: [0],
  ...over,
});

const answer = (r: object) => vi.fn(() => Promise.resolve(r as SlideEditResult));

describe('menus of the Home tab', () => {
  it('the text box menus mark what is set and open the pane', async () => {
    const query = answer({ shapeFormat: { textBox: { columns: 2, anchor: 'ctr', vert: 'horz' } } });
    const c = context({ query });
    const close = vi.fn();
    render(<TextBoxMenu c={c} part="columns" close={close} />);
    const two = await screen.findByRole('menuitem', { name: 'slideRibbon.columnCount.2' });
    await waitFor(() => expect(two.getAttribute('aria-current')).toBe('true'));
    fireEvent.click(screen.getByText('slideRibbon.columnCount.3'));
    expect(c.exec).toHaveBeenCalledWith('format.columns.3');
    fireEvent.click(screen.getByText('slideMenus.moreColumns'));
    expect(c.exec).toHaveBeenCalledWith('format.textBoxPane');
    expect(close).toHaveBeenCalledTimes(2);
  });

  it('Paste offers the forms of the copy, else the plain paste', () => {
    const onPick = vi.fn();
    const c = context({ paste: { choices: () => ['theme', 'picture'], onPick } });
    const { unmount } = render(<PasteMenu c={c} close={() => undefined} />);
    fireEvent.click(screen.getByRole('button', { name: 'pasteOptions.slide.picture' }));
    expect(onPick).toHaveBeenCalledWith('picture');
    unmount();
    const none = context();
    render(<PasteMenu c={none} close={() => undefined} />);
    fireEvent.click(screen.getByRole('button', { name: 'slideEditor.paste' }));
    expect(none.exec).toHaveBeenCalledWith('edit.paste');
  });

  it('layouts are drawn with their placeholders, the one in use marked', async () => {
    const query = answer({
      layoutPreviews: [
        {
          index: 0,
          page: { width: 960, height: 540 },
          boxes: [{ kind: 'title', rect: [0, 0, 1, 0.5] }],
        },
        { index: 1, used: true, page: { width: 960, height: 540 }, boxes: [] },
      ],
    });
    const pick = vi.fn();
    const items = ['Title', 'Blank'].map((label, i) => ({
      id: `design.layout.${i}`,
      label,
      menuHeading: i ? undefined : 'Theme',
      onSelect: () => pick(i),
    }));
    const drawPage = vi.fn(() => <i data-testid="page" />);
    const { container } = render(
      <LayoutGallery
        c={context({ query, drawPage })}
        items={items}
        close={() => undefined}
        pressed
      />,
    );
    expect(await screen.findAllByTestId('page')).toHaveLength(2);
    expect(screen.getByRole('group', { name: 'Theme' })).toBeTruthy();
    expect(screen.getByRole('button', { name: 'Blank' }).getAttribute('aria-pressed')).toBe('true');
    expect(container.querySelectorAll('[style*="50%"]')).toHaveLength(1);
    fireEvent.click(screen.getByRole('button', { name: 'Title' }));
    expect(pick).toHaveBeenCalledWith(0);
  });

  it('eighteen shapes are in reach on Home, nine on the format tabs', () => {
    const tiles = (home: boolean) => {
      const { container, unmount } = render(<>{shapesGallery(context(), home).render}</>);
      const n = container.querySelectorAll('[data-command^="insert."]').length;
      unmount();
      return n;
    };
    expect([tiles(true), tiles(false)]).toEqual([18, 9]);
  });

  it('Insert records sounds and the screen only where the platform can', () => {
    const media = (host: object) =>
      insertTab(context(), [], host)
        .groups.find((g) => g.id === 'media')!
        .items.map((i) => i.id);
    expect(media({})).toEqual(['insert.video', 'insert.audio']);
    expect(media({ record: true, microphone: true })).toEqual([
      'insert.video',
      'insert.audioMenu',
      'insert.screenRecording',
    ]);
  });

  it('Review has the language of the text and the ink', () => {
    const ids = reviewTab(context()).groups.flatMap((g) => g.items.map((i) => i.id));
    expect(ids).toEqual(expect.arrayContaining(['review.language', 'review.hideInk']));
  });

  it('a recorded sound gets the ending of its kind', () => {
    expect(soundExtension('audio/webm;codecs=opus')).toBe('webm');
    expect(soundExtension('audio/wav')).toBe('wav');
  });
});
