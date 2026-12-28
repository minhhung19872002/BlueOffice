// @vitest-environment happy-dom
/** Last Custom Setting of the margins, Refresh Status and the help on a function. */
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { QueryListEntry } from '@blueoffice/platform';
import { act, cleanup, fireEvent, render, renderHook, screen } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { FunctionHelp } from '../src/FunctionHelp';
import { keepMargins, lastMargins } from '../src/lastMargins';
import { endedRows, useRefreshStatus } from '../src/refreshStatus';

afterEach(() => {
  cleanup();
  localStorage.clear();
});

const wrapper = ({ children }: { children: ReactNode }) => (
  <I18nextProvider i18n={createI18n('en-US')}>{children}</I18nextProvider>
);

describe('the last margins', () => {
  it('are those set last; what is damaged counts as none', () => {
    expect(lastMargins()).toBeNull();
    keepMargins({ margins: [1, 1, 2, 2], hfMargins: [0.3, 0.4] });
    expect(lastMargins()).toEqual({ margins: [1, 1, 2, 2], hfMargins: [0.3, 0.4] });
    const key = localStorage.key(0)!;
    localStorage.setItem(key, '{"margins":[1,-2,1,1],"hfMargins":[1,1]}');
    expect(lastMargins()).toBeNull();
    localStorage.setItem(key, '{');
    expect(lastMargins()).toBeNull();
  });
});

describe('the status of a refresh', () => {
  const entry = (name: string, key: string) => ({ name, key }) as QueryListEntry;

  it('tells of each query how it ended', () => {
    const rows = ['A', 'b', 'C', 'D'].map((name) => ({
      name,
      key: null,
      phase: 'reading' as const,
    }));
    const ended = endedRows([...rows, { name: 'E', key: null, phase: 'failed' }], {
      refreshed: [{ name: 'a', rows: 3 }],
      errors: [{ name: 'B', error: 'gone' }],
    } as never);
    expect(ended.map((r) => [r.name, r.phase, r.rows])).toEqual([
      ['A', 'done', 3],
      ['b', 'failed', undefined],
      ['C', 'stopped', undefined],
      ['D', 'stopped', undefined],
      ['E', 'failed', undefined],
    ]);
  });

  it('is stopped while the sources are read, not once the results are put in', async () => {
    const { result } = renderHook(() => useRefreshStatus(), { wrapper });
    act(() => {
      result.current.begin([entry('Sales', 'k1'), entry('Costs', 'k2')]);
      result.current.mark('k1', 'reading');
      result.current.show();
    });
    expect(result.current.running).toBe(true);
    const slow = result.current.stoppable(new Promise(() => undefined));
    const gone = vi.fn();
    slow.catch(gone);
    render(<>{result.current.element}</>, { wrapper });
    expect(screen.getByText('Sales')).toBeTruthy();
    fireEvent.click(screen.getByTestId('refresh-status-stop'));
    await act(async () => Promise.resolve());
    expect(gone).toHaveBeenCalledOnce();
    expect(result.current.stopped()).toBe(true);
    act(() => result.current.end(null));
    expect(result.current.running).toBe(false);
    act(() => {
      result.current.begin([entry('Sales', 'k1')]);
      result.current.mark(null, 'calculating');
    });
    expect(result.current.running).toBe(false);
  });
});

it('the help on a function names every argument', () => {
  const close = vi.fn();
  render(<FunctionHelp name="VLOOKUP" onClose={close} />, { wrapper });
  const text = screen.getByTestId('function-help-dialog').textContent ?? '';
  expect(text).toContain('=VLOOKUP(');
  expect(text.match(/\((required|optional)\)/gi)).toHaveLength(4);
  fireEvent.click(screen.getByRole('button', { name: 'Close' }));
  expect(close).toHaveBeenCalled();
});
