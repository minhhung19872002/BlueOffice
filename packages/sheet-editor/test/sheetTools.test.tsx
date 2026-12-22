// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { ForecastInfo, SheetCommand, SheetHost } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import type { ReactElement } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { findComment, stepComment } from '../src/commentNav';
import { ConnectionsDialog, RecentSourcesDialog } from '../src/connections';
import { ForecastDialog, timeText, timeValue } from '../src/forecast';
import { selectionZoom } from '../src/gridFeel';
import { linkAddress, linkCommands, LinkDialog } from '../src/hyperlinks';
import { SheetOptions } from '../src/pageControls';
import { ThemeGallery } from '../src/pageLooks';
import { recentSources, rememberSource } from '../src/recentSources';

afterEach(cleanup);

const i18n = createI18n('en-US');
const wrap = (ui: ReactElement) => render(<I18nextProvider i18n={i18n}>{ui}</I18nextProvider>);
const hostOf = (answer: (cmd: SheetCommand) => unknown) =>
  ({ exec: vi.fn(async (cmd: SheetCommand) => answer(cmd)) }) as unknown as SheetHost;

describe('previous / next comment', () => {
  const at = (row: number, col: number) => ({ row, col });
  const list = [at(4, 0), at(1, 3), at(1, 1)];

  it('goes row by row', () => {
    expect(stepComment(list, at(1, 1), true)).toEqual(at(1, 3));
    expect(stepComment(list, at(4, 0), true)).toBeNull();
    expect(stepComment(list, at(4, 0), false)).toEqual(at(1, 3));
    expect(stepComment(list, null, false)).toEqual(at(4, 0));
  });

  it('goes on to the other sheets and round the workbook', async () => {
    const sheets = [[at(2, 2)], [], [at(0, 0), at(5, 5)]];
    const host = hostOf((c) => (c.cmd === 'comments' ? sheets[c.sheet] : null));
    const from = { sheet: 0, row: 2, col: 2 };
    expect(await findComment(host, 3, from, true)).toEqual({ sheet: 2, row: 0, col: 0 });
    expect(await findComment(host, 3, from, false)).toEqual({ sheet: 2, row: 5, col: 5 });
    expect(await findComment(host, 3, { sheet: 2, row: 5, col: 5 }, true)).toEqual(from);
    const only = hostOf((c) => (c.cmd === 'comments' && c.sheet === 0 ? [at(2, 2)] : []));
    expect(await findComment(only, 2, from, true)).toEqual(from);
    expect(
      await findComment(
        hostOf(() => []),
        2,
        from,
        true,
      ),
    ).toBeNull();
  });
});

describe('links', () => {
  it('completes an address and refuses schemes a link may not open', () => {
    expect(linkAddress('example.com/a')).toBe('https://example.com/a');
    expect(linkAddress('localhost:8080/x')).toBe('https://localhost:8080/x');
    expect(linkAddress('an@example.com')).toBe('mailto:an@example.com');
    expect(linkAddress('http://a.b')).toBe('http://a.b');
    expect(linkAddress('javascript:alert(1)')).toBeNull();
    expect(linkAddress('file:///c:/x')).toBeNull();
    expect(linkAddress('two words')).toBeNull();
  });

  it('a text that looks like a formula stays text', () => {
    const cmds = linkCommands(
      0,
      1,
      2,
      { target: 'https://a.b', location: null, tooltip: null },
      '=x',
    );
    expect(cmds.map((c) => c.cmd)).toEqual(['setInputs', 'setHyperlink', 'format']);
    expect(cmds[0]).toMatchObject({ cells: [[1, 2, "'=x"]] });
  });

  it('links to a place of the workbook', () => {
    const onApply = vi.fn();
    wrap(
      <LinkDialog
        link={null}
        text=""
        textLocked={false}
        sheets={['Sheet1', "Bob's"]}
        onApply={onApply}
        onRemove={() => undefined}
        onClose={() => undefined}
      />,
    );
    expect(screen.getByTestId<HTMLButtonElement>('sheet-link-ok').disabled).toBe(true);
    fireEvent.change(screen.getByTestId('sheet-link-kind'), { target: { value: 'place' } });
    fireEvent.change(screen.getByTestId('sheet-link-sheet'), { target: { value: "Bob's" } });
    fireEvent.change(screen.getByTestId('sheet-link-cell'), { target: { value: 'c3' } });
    fireEvent.click(screen.getByTestId('sheet-link-ok'));
    expect(onApply).toHaveBeenCalledWith(
      { target: null, location: "'Bob''s'!C3", tooltip: null },
      "Bob's!C3",
    );
  });
});

describe('data sources', () => {
  beforeEach(() => localStorage.clear());

  it('remembers the last source first and opens the picked one', () => {
    rememberSource({ kind: 'csv', key: 'C:\\Data\\a.csv' });
    rememberSource({ kind: 'web', key: 'https://a.b/t' });
    rememberSource({ kind: 'csv', key: 'C:\\Data\\a.csv' });
    expect(recentSources().map((s) => s.kind)).toEqual(['csv', 'web']);
    const onOpen = vi.fn();
    wrap(<RecentSourcesDialog onOpen={onOpen} onClose={() => undefined} />);
    fireEvent.click(screen.getByText('https://a.b/t', { selector: 'td' }));
    fireEvent.click(screen.getByTestId('recent-sources-open'));
    expect(onOpen).toHaveBeenCalledWith({ kind: 'web', key: 'https://a.b/t' });
  });

  it('ignores a broken stored list', () => {
    localStorage.setItem('blueoffice.sheet.recentSources', '[{"kind":"exe","key":"x"},null,3]');
    expect(recentSources()).toEqual([]);
  });

  it('lists the queries and the linked workbooks', async () => {
    const host = hostOf((c) =>
      c.cmd === 'queryList'
        ? { queries: [{ name: 'Sales', table: 'Sales', sheetName: 'Data', sheet: 1 }] }
        : { links: [{ index: 0, source: 'Prices.xlsx', target: 'C:\\Prices.xlsx' }] },
    );
    const onLinks = vi.fn();
    wrap(
      <ConnectionsDialog
        host={host}
        onQuery={vi.fn()}
        onLinks={onLinks}
        onClose={() => undefined}
      />,
    );
    expect(await screen.findByText('Data ▸ Sales')).toBeDefined();
    fireEvent.doubleClick(screen.getByText('C:\\Prices.xlsx'));
    expect(onLinks).toHaveBeenCalled();
  });
});

describe('forecast sheet', () => {
  const info: ForecastInfo = {
    range: { r0: 0, c0: 0, r1: 12, c1: 1 },
    timeline: 'Month',
    values: 'Sales',
    dates: true,
    date1904: false,
    first: 45292,
    last: 45627,
    end: 45717,
    points: 12,
  };

  it('shows serial dates as calendar dates', () => {
    expect(timeText(45292, true, false)).toBe('2024-01-01');
    expect(timeValue('2024-01-01', true, false)).toBe(45292);
    expect(timeText(43830, true, true)).toBe('2024-01-01');
    expect(timeValue('2,5', false, false)).toBe(2.5);
    expect(timeValue('', true, false)).toBeNull();
  });

  it('checks the settings and sends them', () => {
    const onApply = vi.fn();
    wrap(<ForecastDialog info={info} onApply={onApply} onClose={() => undefined} />);
    const ok = screen.getByTestId<HTMLButtonElement>('forecast-ok');
    fireEvent.change(screen.getByTestId('forecast-end'), { target: { value: '2024-01-01' } });
    expect(ok.disabled).toBe(true);
    expect(screen.getByRole('alert').textContent).toContain('end');
    fireEvent.change(screen.getByTestId('forecast-end'), { target: { value: '2025-06-01' } });
    fireEvent.change(screen.getByTestId('forecast-season'), { target: { value: '4' } });
    fireEvent.click(screen.getByTestId('forecast-bounds'));
    fireEvent.click(ok);
    expect(onApply).toHaveBeenCalledWith({
      end: 45809,
      start: 45627,
      seasonality: 4,
      zeros: false,
      aggregation: 1,
      statistics: false,
      columns: false,
    });
  });
});

describe('page looks', () => {
  const themes = {
    themes: [
      { id: 'ocean', colors: Array<string>(12).fill('112233'), major: 'A', minor: 'B' },
      { id: 'slate', colors: Array<string>(12).fill('445566'), major: 'A', minor: 'B' },
    ],
    effects: ['flat', 'soft'],
    current: { colors: 'slate', fonts: null, effects: 'soft' },
  };

  it.each([
    ['colors', ['Ocean', 'Slate'], 'slate'],
    ['fonts', ['Ocean'], 'ocean'],
    ['effects', ['Flat', 'Soft'], 'flat'],
  ] as const)('%s: one entry per choice, a pick changes that part', async (part, names, pick) => {
    const exec = vi.fn(async () => null);
    wrap(
      <ThemeGallery
        part={part}
        label={part}
        host={hostOf(() => themes)}
        exec={exec}
        close={() => undefined}
      />,
    );
    const items = await screen.findAllByRole('menuitemradio');
    expect(items.map((i) => i.firstChild?.textContent)).toEqual(names);
    fireEvent.click(items.find((i) => i.dataset.themeId === pick)!);
    expect(exec).toHaveBeenCalledWith({ cmd: 'applyTheme', id: pick, part });
  });

  it('View and Print of the gridlines are separate boxes', async () => {
    const exec = vi.fn(async () => null);
    wrap(
      <SheetOptions
        host={hostOf(() => ({ gridLines: true, extra: { headings: false } }))}
        sheet={2}
        revision={0}
        exec={exec}
        view={{ gridlines: true, headings: true }}
      />,
    );
    await vi.waitFor(() =>
      expect(screen.getByTestId<HTMLInputElement>('page-print-gridlines').checked).toBe(true),
    );
    fireEvent.click(screen.getByTestId('page-view-gridlines'));
    expect(exec).toHaveBeenLastCalledWith({ cmd: 'setSheetView', sheet: 2, gridlines: false });
    fireEvent.click(screen.getByTestId('page-print-headings'));
    expect(exec).toHaveBeenLastCalledWith({ cmd: 'setPageSetup', sheet: 2, headings: true });
  });
});

describe('zoom to selection', () => {
  const window = { w: 1000, h: 500 };
  const none = { w: 0, h: 0 };
  it('fits the narrower way, within 10–400 %', () => {
    expect(selectionZoom({ w: 500, h: 100 }, window, none, 1)).toBe(2);
    expect(selectionZoom({ w: 100, h: 1000 }, window, none, 1)).toBe(0.5);
    expect(selectionZoom({ w: 10, h: 10 }, window, none, 1)).toBe(4);
    expect(selectionZoom({ w: 1e6, h: 10 }, window, none, 1)).toBe(0.1);
    expect(selectionZoom({ w: 0, h: 10 }, window, none, 1)).toBe(1);
  });
});
