// @vitest-environment happy-dom
import { cleanup, fireEvent, render, screen, within } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { BackstageRecent, BackstageTemplates, type FolderList } from '../src';

afterEach(cleanup);

const labels = {
  recent: 'Recent',
  pinned: 'Pinned',
  folders: 'Folders',
  search: 'Search',
  name: 'Name',
  time: 'Opened',
  empty: 'none',
  noPinned: 'no pins',
  noMatch: 'nothing',
  pin: 'Pin',
  unpin: 'Unpin',
  up: 'Up',
};
const files = [
  { id: 'C:/a/Kế hoạch.xlsx', name: 'Kế hoạch.xlsx', detail: 'C:/a', pinned: true, group: 'P' },
  { id: 'C:/b/Two.xlsx', name: 'Two.xlsx', detail: 'C:/b', pinned: false, group: 'Today' },
];

function list(folder: FolderList | null = null) {
  const on = { open: vi.fn(), pin: vi.fn(), folder: vi.fn() };
  render(
    <BackstageRecent
      app="sheet"
      files={files}
      folders={[{ name: 'a', path: 'C:/a' }]}
      folder={folder}
      onFolder={on.folder}
      onOpen={on.open}
      onTogglePin={on.pin}
      grouped
      labels={labels}
    />,
  );
  return on;
}

describe('files of the Open page', () => {
  it('groups, opens and pins', () => {
    const on = list();
    expect(within(screen.getByRole('list', { name: 'P' })).getAllByRole('listitem')).toHaveLength(
      1,
    );
    fireEvent.click(screen.getByText('Two.xlsx'));
    expect(on.open).toHaveBeenCalledWith(files[1]);
    fireEvent.click(screen.getByRole('button', { name: 'Unpin: Kế hoạch.xlsx' }));
    expect(on.pin).toHaveBeenCalledWith(files[0]);
  });

  it('finds names without their marks', () => {
    list();
    fireEvent.change(screen.getByTestId('backstage-search'), { target: { value: 'ke hoach' } });
    expect(screen.queryByText('Two.xlsx')).toBeNull();
    expect(screen.getByText('Kế hoạch.xlsx')).toBeTruthy();
    fireEvent.change(screen.getByTestId('backstage-search'), { target: { value: 'zz' } });
    expect(screen.getByText('nothing')).toBeTruthy();
  });

  it('changes the list with the arrow keys and looks into a folder', () => {
    const on = list();
    const recent = screen.getByRole('tab', { name: 'Recent' });
    fireEvent.keyDown(recent, { key: 'ArrowRight' });
    expect(screen.getByRole('tab', { name: 'Pinned' }).getAttribute('aria-selected')).toBe('true');
    expect(screen.queryByText('Two.xlsx')).toBeNull();
    fireEvent.click(screen.getByRole('tab', { name: 'Folders' }));
    fireEvent.click(screen.getByTitle('C:/a'));
    expect(on.folder).toHaveBeenLastCalledWith('C:/a');
  });

  it('shows what a folder holds and goes up', () => {
    const on = list({
      path: 'C:/a',
      up: 'C:/',
      folders: [{ name: 'sub', path: 'C:/a/sub' }],
      files: [{ id: 'C:/a/x.xlsx', name: 'x.xlsx', pinned: false }],
    });
    fireEvent.click(screen.getByText('sub'));
    expect(on.folder).toHaveBeenLastCalledWith('C:/a/sub');
    fireEvent.click(screen.getByRole('button', { name: 'Up' }));
    expect(on.folder).toHaveBeenLastCalledWith('C:/');
    expect(screen.getByText('x.xlsx')).toBeTruthy();
  });
});

it('offers the blank file and the templates, found by name', () => {
  const start = vi.fn();
  const pick = vi.fn();
  render(
    <BackstageTemplates
      app="sheet"
      blank={{ label: 'Blank', command: { id: 'file.new', label: 'New', onSelect: start } }}
      templates={[
        { id: 'a', name: 'Budget', picture: 'a.png', onSelect: pick },
        { id: 'b', name: 'Loan', picture: 'b.png', onSelect: vi.fn() },
      ]}
      search="Search templates"
      noMatch="none"
    />,
  );
  fireEvent.click(screen.getByText('Blank'));
  expect(start).toHaveBeenCalled();
  fireEvent.change(screen.getByTestId('template-search'), { target: { value: 'bud' } });
  expect(screen.queryByText('Loan')).toBeNull();
  fireEvent.click(screen.getByText('Budget'));
  expect(pick).toHaveBeenCalled();
});
