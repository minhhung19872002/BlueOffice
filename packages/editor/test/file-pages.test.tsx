// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { DocProperties } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { FileBackstage, notePrinted, type FileBackstageProps } from '../src/FileBackstage';
import { todaySerial } from '../src/fileTemplates';
import { PrintMargins } from '../src/print/PrintMargins';
import { belongsTo, dayGroup, folderOf, foldersOf, recentRows } from '../src/recentRows';

afterEach(cleanup);
const i18n = createI18n('en-US');
const wrap = (n: ReactNode) => render(<I18nextProvider i18n={i18n}>{n}</I18nextProvider>);

const NOW = new Date(2026, 11, 27, 15, 0).getTime();
const HOUR = 3_600_000;
const text = { time: String, group: String };

describe('the rows of the Home and Open pages', () => {
  it('lead with the pinned files and put the others under their day', () => {
    const rows = recentRows(
      'sheet',
      [
        { name: 'old.xlsx', path: 'C:\\a\\old.xlsx', openedAt: NOW - 30 * 24 * HOUR },
        { name: 'now.xlsx', path: 'C:\\a\\now.xlsx', openedAt: NOW - HOUR },
        { name: 'letter.docx', path: 'C:\\b\\letter.docx', openedAt: NOW },
        { name: 'pin.xlsx', path: 'C:\\b\\pin.xlsx', openedAt: NOW - 2 * HOUR },
      ],
      [{ name: 'pin.xlsx', path: 'C:\\b\\pin.xlsx' }],
      NOW,
      text,
    );
    expect(rows.map((r) => [r.name, r.group])).toEqual([
      ['pin.xlsx', 'pinned'],
      ['now.xlsx', 'today'],
      ['old.xlsx', 'older'],
    ]);
    expect(foldersOf(rows)).toEqual([
      { path: 'C:\\b', name: 'b' },
      { path: 'C:\\a', name: 'a' },
    ]);
  });

  it('know the day, the folder and the app of a file', () => {
    expect(dayGroup(NOW - 16 * HOUR, NOW)).toBe('yesterday');
    expect(dayGroup(NOW - 72 * HOUR, NOW)).toBe('week');
    expect(folderOf('C:\\a.docx')).toBe('C:\\');
    expect(folderOf('/a.docx')).toBe('/');
    expect(folderOf('a.docx')).toBe('');
    expect(belongsTo('doc', 'x.pdf')).toBe(true);
    expect(belongsTo('doc', 'x.pptx')).toBe(false);
  });
});

it('counts the days of a workbook', () => {
  expect(todaySerial(new Date(2026, 0, 1))).toBe(46_023);
});

describe('margins over the page of the Print page', () => {
  const page = { width: 600, height: 800 };
  it('move with the arrow keys and the pointer', () => {
    const onChange = vi.fn();
    wrap(
      <PrintMargins page={page} margins={{ values: { left: 72, right: 36, top: 54 }, onChange }} />,
    );
    expect(screen.queryByTestId('print-margin-header')).toBeNull();
    const right = screen.getByTestId('print-margin-right');
    expect(right.style.left).toBe('94%');
    fireEvent.keyDown(right, { key: 'ArrowLeft' });
    expect(onChange).toHaveBeenLastCalledWith('right', 40.5);
    fireEvent.keyDown(right, { key: 'ArrowUp' });
    expect(onChange).toHaveBeenCalledTimes(1);
    const top = screen.getByTestId('print-margin-top');
    vi.spyOn(top.parentElement!, 'getBoundingClientRect').mockReturnValue({
      left: 0,
      top: 0,
      width: 300,
      height: 400,
    } as DOMRect);
    fireEvent.pointerDown(top, { clientX: 10, clientY: 27, pointerId: 1 });
    fireEvent.pointerMove(top, { clientX: 10, clientY: 50, pointerId: 1 });
    expect(top.style.top).toBe('12.5%');
    fireEvent.pointerUp(top, { clientX: 10, clientY: 50, pointerId: 1 });
    expect(onChange).toHaveBeenLastCalledWith('top', 100);
  });
});

const EMPTY: DocProperties = {
  title: '',
  subject: '',
  author: '',
  keywords: '',
  comments: '',
  category: '',
  status: '',
  company: '',
  manager: '',
  lastModifiedBy: '',
  created: '',
  modified: '',
  revision: '',
  lastPrinted: '',
  size: 10,
};

function pages(over: Partial<FileBackstageProps>) {
  wrap(
    <FileBackstage
      app="sheet"
      open
      onClose={vi.fn()}
      commands={{ has: () => true, enabled: () => true, run: vi.fn() }}
      hasDocument
      fileName="a.xlsx"
      shell={{
        recentFiles: async () => [],
        getSetting: async () => null,
        setSetting: async () => {},
      }}
      onSaveAs={vi.fn()}
      {...over}
    />,
  );
}

describe('the File screen', () => {
  it('shows the dates of the file system where the file has none', async () => {
    const times = vi.fn(async () => ({
      created: new Date(2020, 4, 6, 7, 8).getTime(),
      modified: new Date(2021, 4, 6, 7, 8).getTime(),
    }));
    pages({
      properties: { load: async () => EMPTY, save: async () => EMPTY },
      place: { path: () => 'C:/a.xlsx', copy: async () => {}, times },
    });
    await waitFor(() => expect(screen.getByTestId('prop-created').textContent).toContain('2020'));
    expect(screen.getByTestId('prop-modified').textContent).toContain('2021');
    expect(times).toHaveBeenCalledWith('C:/a.xlsx');
  });

  it('starts a file from a template', () => {
    const onTemplate = vi.fn();
    pages({ onTemplate });
    const nav = screen.getByRole('navigation', { name: 'File' });
    fireEvent.click(within(nav).getByRole('button', { name: 'New' }));
    fireEvent.change(screen.getByTestId('template-search'), { target: { value: 'invoice' } });
    const found = document.querySelectorAll<HTMLElement>('[data-template]');
    expect(Array.from(found, (b) => b.dataset.template)).toEqual(['invoice']);
    fireEvent.click(found[0]!);
    expect(onTemplate).toHaveBeenCalledWith('invoice', i18n.t('sheetTemplates.invoice.name'));
  });

  it('notes when the file was printed', () => {
    const save = vi.fn(async () => EMPTY);
    notePrinted({ save });
    expect(save).toHaveBeenCalledWith({
      lastPrinted: expect.stringMatching(/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/),
    });
    notePrinted(undefined);
  });
});
