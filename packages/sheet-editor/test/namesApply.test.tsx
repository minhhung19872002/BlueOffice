// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { SheetHost } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { ApplyNamesDialog } from '../src/namesApply';
import { OutlineSettingsDialog } from '../src/outlineSettings';
import { withArea } from '../src/printAreas';

const range = { r0: 0, c0: 0, r1: 4, c1: 1 };
const show = (node: ReactNode) =>
  render(<I18nextProvider i18n={createI18n('en-US')}>{node}</I18nextProvider>);
const hostOf = (exec: (cmd: Record<string, unknown>) => unknown) =>
  ({
    exec: vi.fn((c: Record<string, unknown>) => Promise.resolve(exec(c))),
  }) as unknown as SheetHost & { exec: ReturnType<typeof vi.fn> };

afterEach(cleanup);

describe('Apply Names', () => {
  const names = [
    { name: 'Rate', refersTo: '=Sheet1!$B$1', scope: null },
    { name: 'Local', refersTo: '=Sheet2!$B$1', scope: 1 },
    { name: 'Total', refersTo: '=Sheet1!$B$9', scope: 0 },
  ];
  const open = (host: SheetHost) => {
    const seen = { onApplied: vi.fn(), onClose: vi.fn(), fail: vi.fn() };
    show(
      <ApplyNamesDialog host={host} sheet={0} range={range} onDone={() => undefined} {...seen} />,
    );
    return seen;
  };

  it('puts in the chosen names of this sheet and of the workbook', async () => {
    const host = hostOf((c) => (c.cmd === 'nameList' ? names : { changed: 3 }));
    const seen = open(host);
    await waitFor(() => expect(screen.getAllByRole('option')).toHaveLength(2));
    fireEvent.click(screen.getByTestId('apply-names-ignoreAbsolute'));
    fireEvent.click(screen.getByTestId('apply-names-columnRow'));
    fireEvent.click(screen.getByTestId('apply-names-ok'));
    await waitFor(() => expect(seen.onApplied).toHaveBeenCalledWith(3));
    expect(host.exec).toHaveBeenLastCalledWith({
      cmd: 'applyNames',
      sheet: 0,
      range,
      names: [
        { name: 'Rate', scope: null },
        { name: 'Total', scope: 0 },
      ],
      ignoreAbsolute: false,
      useRowColumn: true,
      omitColumn: true,
      omitRow: true,
      columnFirst: true,
    });
    expect(seen.onClose).toHaveBeenCalled();
  });

  it('says that no formula refers to the names, and stays open', async () => {
    const host = hostOf((c) => {
      if (c.cmd === 'nameList') return names;
      throw new Error('applyNames: none');
    });
    const seen = open(host);
    await waitFor(() => expect(screen.getAllByRole('option')).toHaveLength(2));
    fireEvent.click(screen.getByTestId('apply-names-ok'));
    expect(await screen.findByRole('alert')).toBeTruthy();
    expect(seen.onClose).not.toHaveBeenCalled();
    expect(seen.fail).not.toHaveBeenCalled();
  });
});

describe('Outline Settings', () => {
  it('shows what the sheet has, keeps a change and styles or creates', async () => {
    const host = hostOf((c) =>
      c.cmd === 'outlineOptions' ? { below: true, right: true, styles: false } : {},
    );
    const seen = { onClose: vi.fn(), onCreate: vi.fn(), fail: vi.fn() };
    show(
      <OutlineSettingsDialog
        host={host}
        sheet={2}
        range={null}
        onDone={() => undefined}
        {...seen}
      />,
    );
    const below = await screen.findByTestId<HTMLInputElement>('outline-below');
    await waitFor(() => expect(below.checked).toBe(true));
    fireEvent.click(below);
    fireEvent.click(screen.getByTestId('outline-apply'));
    await waitFor(() => expect(seen.onClose).toHaveBeenCalled());
    const change = { cmd: 'setOutlineOptions', sheet: 2, below: false, right: true, styles: false };
    expect(host.exec).toHaveBeenLastCalledWith({ ...change, apply: true, range: null });
    expect(seen.onCreate).not.toHaveBeenCalled();
    fireEvent.click(screen.getByTestId('outline-create'));
    await waitFor(() => expect(seen.onCreate).toHaveBeenCalled());
    expect(host.exec).toHaveBeenLastCalledWith(change);
  });
});

describe('Add to Print Area', () => {
  const a = { r0: 0, c0: 0, r1: 4, c1: 1 };
  const d = { r0: 0, c0: 3, r1: 4, c1: 4 };
  it('adds a range, joins it with the one beside it and refuses printed cells', () => {
    expect(withArea([], a)).toEqual([a]);
    expect(withArea([a], d)).toEqual([a, d]);
    expect(withArea([a, d], { r0: 5, c0: 0, r1: 8, c1: 1 })).toEqual([d, { ...a, r1: 8 }]);
    expect(withArea([a], { r0: 0, c0: 0, r1: 1, c1: 0 })).toBeNull();
    expect(withArea([a], { r0: 3, c0: 1, r1: 5, c1: 2 })).toBeNull();
  });
});
