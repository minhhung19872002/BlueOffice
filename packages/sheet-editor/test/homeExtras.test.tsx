// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { FoundCell, SheetCommand, SheetHost, SheetRange } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactElement } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { FindMemory, FindReplaceDialog, nextMatch } from '../src/findCells';
import { GoToSpecialDialog } from '../src/goToSpecial';
import { clearRanges, nowText } from '../src/homeExtras';
import { formatKeyCommand } from '../src/homeFormat';
import { pasteCommands, PasteSpecialDialog } from '../src/pasteSpecial';

afterEach(cleanup);
const i18n = createI18n('en-US');
const wrap = (ui: ReactElement) => render(<I18nextProvider i18n={i18n}>{ui}</I18nextProvider>);
const base = { sheet: 0, row: 1, col: 2, range: { r0: 1, c0: 2, r1: 1, c1: 2 } };

describe('Paste Special', () => {
  it('makes one or two commands of a choice', () => {
    expect(pasteCommands({ kind: 'widths' }, base)).toMatchObject([
      { cmd: 'pasteAspect', aspect: 'widths', row: 1, col: 2 },
    ]);
    expect(
      pasteCommands({ kind: 'valuesNumbers', operation: 'add', skipBlanks: true }, base),
    ).toMatchObject([
      { cmd: 'paste', mode: 'values', operation: 'add', skipBlanks: true },
      { cmd: 'pasteAspect', aspect: 'numberFormats' },
    ]);
    expect(pasteCommands({ kind: 'mergeRules' }, base)).toMatchObject([
      { cmd: 'paste', mode: 'all', mergeRules: true },
    ]);
    // The dialog leaves pictures and charts, the menu brings them.
    expect(pasteCommands({ kind: 'all', cellsOnly: true }, base)[0]).toHaveProperty(
      'cellsOnly',
      true,
    );
    expect(pasteCommands({ kind: 'sourceTheme' }, base)[0]).not.toHaveProperty('cellsOnly');
    // Formats are not calculated with.
    expect(pasteCommands({ kind: 'formats', operation: 'add' }, base)[0]).not.toHaveProperty(
      'operation',
    );
  });

  it('gives the choice of the dialog', () => {
    const onPaste = vi.fn();
    wrap(<PasteSpecialDialog onClose={vi.fn()} onPaste={onPaste} />);
    fireEvent.click(screen.getByTestId('paste-special-values'));
    fireEvent.click(screen.getByTestId('paste-special-multiply'));
    fireEvent.click(screen.getByTestId('paste-special-transpose'));
    fireEvent.click(screen.getByTestId('paste-special-ok'));
    expect(onPaste).toHaveBeenCalledWith({
      kind: 'values',
      operation: 'multiply',
      skipBlanks: false,
      transpose: true,
      cellsOnly: true,
    });
  });
});

describe('Find and Replace', () => {
  const cell = (row: number, col: number): FoundCell => ({
    sheet: 0,
    row,
    col,
    sheetName: 'Sheet1',
    name: '',
    value: `v${row}${col}`,
    formula: '',
  });

  it('goes on from the cell shown, by rows or by columns, and round', () => {
    const found = [cell(0, 0), cell(0, 3), cell(2, 1)];
    expect(nextMatch(found, { sheet: 0, row: 0, col: 1 }, false, false)).toBe(1);
    expect(nextMatch(found, { sheet: 0, row: 2, col: 1 }, false, false)).toBe(0);
    expect(nextMatch(found, { sheet: 0, row: 0, col: 0 }, false, true)).toBe(2);
    const down = [cell(0, 0), cell(2, 1), cell(0, 3)];
    expect(nextMatch(down, { sheet: 0, row: 2, col: 1 }, true, false)).toBe(2);
    expect(nextMatch([], { sheet: 0, row: 0, col: 0 }, false, false)).toBe(-1);
  });

  const open = (
    matches: FoundCell[],
    replace = false,
    ranges: SheetRange[] = [],
    memory = new FindMemory(),
  ) => {
    const calls: SheetCommand[] = [];
    const host = {
      exec: async (cmd: SheetCommand) => {
        calls.push(cmd);
        return cmd.cmd === 'findCells' ? { matches, more: false } : { count: matches.length };
      },
    } as unknown as SheetHost;
    const onSelect = vi.fn();
    wrap(
      <FindReplaceDialog
        host={host}
        place={{ sheet: 0, active: { row: 0, col: 0 }, ranges }}
        memory={memory}
        request={{ replace }}
        settle={async () => true}
        onClose={vi.fn()}
        onDone={vi.fn()}
        fail={(e) => {
          throw e;
        }}
        onSelect={onSelect}
      />,
    );
    return { calls, onSelect };
  };

  it('Find All lists the cells; a click on one shows it', async () => {
    const { calls, onSelect } = open([cell(1, 0), cell(4, 2)]);
    fireEvent.click(screen.getByTestId('find-options'));
    fireEvent.change(screen.getByTestId('find-look-in'), { target: { value: 'notes' } });
    fireEvent.change(screen.getByTestId('find-order'), { target: { value: 'columns' } });
    fireEvent.change(screen.getByTestId('find-within'), { target: { value: 'workbook' } });
    fireEvent.change(screen.getByTestId('find-query'), { target: { value: 'v*' } });
    fireEvent.click(screen.getByTestId('find-all'));
    await screen.findByTestId('find-list');
    expect(calls[0]).toMatchObject({
      cmd: 'findCells',
      spec: { query: 'v*', lookIn: 'notes', byColumns: true, sheet: null },
    });
    expect(screen.getByText('$C$5')).toBeTruthy();
    fireEvent.click(screen.getByText('v42'));
    expect(onSelect).toHaveBeenLastCalledWith({ sheet: 0, row: 4, col: 2 });
  });

  it('Replace All sends the text; nothing found is said', async () => {
    const { calls } = open([], true);
    fireEvent.change(screen.getByTestId('find-query'), { target: { value: 'a' } });
    fireEvent.change(screen.getByTestId('find-replacement'), { target: { value: 'b' } });
    fireEvent.click(screen.getByTestId('replace-all'));
    await screen.findByTestId('find-notice');
    expect(calls[0]).toMatchObject({ cmd: 'replaceCells', with: 'b' });
  });

  it('looks in the selected cells only, and keeps what was typed for the next time', async () => {
    const memory = new FindMemory();
    const two = { r0: 0, c0: 0, r1: 1, c1: 0 };
    const { calls } = open([cell(1, 0)], false, [two], memory);
    expect(memory.usable).toBe(false);
    fireEvent.change(screen.getByTestId('find-query'), { target: { value: 'x' } });
    fireEvent.click(screen.getByTestId('find-next'));
    await waitFor(() => expect(calls[0]).toMatchObject({ spec: { sheet: 0, ranges: [two] } }));
    cleanup();
    expect(memory.usable).toBe(true);
    open([], false, [], memory);
    expect((screen.getByTestId('find-query') as HTMLInputElement).value).toBe('x');
  });
});

describe('Go To Special', () => {
  it('asks for the kinds of result of formulas only', async () => {
    const onOk = vi.fn();
    wrap(<GoToSpecialDialog onClose={vi.fn()} onOk={onOk} />);
    expect(screen.queryByTestId('goto-special-value-text')).toBeNull();
    fireEvent.click(screen.getByTestId('goto-special-formulas'));
    fireEvent.click(screen.getByTestId('goto-special-value-text'));
    fireEvent.click(screen.getByTestId('goto-special-ok'));
    await waitFor(() =>
      expect(onOk).toHaveBeenCalledWith({
        kind: 'formulas',
        values: { numbers: true, text: false, logicals: true, errors: true },
      }),
    );
  });
});

describe('Home commands', () => {
  const key = (code: string, shiftKey: boolean) =>
    formatKeyCommand({ key: ';', code, ctrlKey: true, metaKey: false, shiftKey, altKey: false });
  it('Ctrl+; types the date, with Shift the time', () => {
    expect([key('Semicolon', false), key('Semicolon', true)]).toEqual([
      'insert.today',
      'insert.now',
    ]);
    const at = new Date(2026, 11, 26, 9, 5);
    expect(nowText('date', 'vi-VN', at)).toBe('26/12/2026');
    expect(nowText('date', 'en-US', at)).toBe('12/26/2026');
    expect(nowText('time', 'en-US', at)).toBe('9:05 AM');
  });
  it('Clear Rules of the sheet takes every cell', () => {
    expect(clearRanges('sheet', [], null, null)).toEqual([
      { r0: 0, c0: 0, r1: 1_048_575, c1: 16_383 },
    ]);
    expect(clearRanges('table', [], base.range, null)).toEqual([base.range]);
  });
});
