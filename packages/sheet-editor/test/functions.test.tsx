// @vitest-environment happy-dom
/** Function Arguments and what is behind it: calls of a formula, arguments, help texts. */
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { SheetHost } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { FunctionArgumentsDialog } from '../src/FunctionArgumentsDialog';
import {
  callFor,
  callsOf,
  needsQuotes,
  pathTo,
  plainArgument,
  relativeRef,
  withArgs,
} from '../src/functionCall';
import {
  argKind,
  argumentWord,
  boxCount,
  describe as about,
  describedFunctions,
  descriptionKey,
  functionInfo,
  helpKey,
  keepUserFunctions,
  paramAt,
  userFunctions,
} from '../src/functionInfo';
import { InsertFunctionDialog, searchFunctions } from '../src/InsertFunctionDialog';
import { argumentHint } from '../src/formulaEdit';

afterEach(cleanup);
const i18n = createI18n('en-US');

describe('calls of a formula', () => {
  it('finds nested calls and leaves strings, sheet names, arrays and columns alone', () => {
    const f = `=IF(SUM('My (1), 2'!A1:A3,{1,2;3,4})>2,"a,(b",T[[#All],[x,y]])`;
    expect(callsOf(f).map((c) => [c.name, c.args])).toEqual([
      ['IF', [`SUM('My (1), 2'!A1:A3,{1,2;3,4})>2`, '"a,(b"', 'T[[#All],[x,y]]']],
      ['SUM', [`'My (1), 2'!A1:A3`, '{1,2;3,4}']],
    ]);
    expect(callsOf('plain (text)')).toEqual([]);
    expect(callsOf('=(1+2)*NOW()').map((c) => [c.name, c.args])).toEqual([['NOW', []]]);
  });

  it('reads semicolons, decimal commas and a call still open', () => {
    expect(callsOf('=ROUND(1,25;1)')[0]!.args).toEqual(['1,25', '1']);
    expect(callsOf('=SUM(A1,ROUND(B1')).toHaveLength(2);
    expect(plainArgument('1,5', ',')).toBe('1.5');
    expect(plainArgument('MAX(1,5)', ',')).toBe('MAX(1,5)');
    expect(plainArgument('1,5', '.')).toBe('1,5');
  });

  it('picks the call at the caret, else the first', () => {
    const f = '=1+IF(A1,SUM(B1),2)';
    expect(callFor(f, f.indexOf('B1'))?.name).toBe('SUM');
    expect(callFor(f, f.indexOf('2'))?.name).toBe('IF');
    expect(callFor(f, 0)?.name).toBe('IF');
    expect(callFor('=A1', 0)).toBeNull();
    expect(pathTo(f, f.indexOf('SUM')).map((c) => c.name)).toEqual(['IF', 'SUM']);
  });

  it('writes the arguments back into their call only', () => {
    expect(withArgs('=1+IF(A1,SUM(B1),2)*3', 9, ['C1', 'C2', '', ''])).toBe(
      '=1+IF(A1,SUM(C1,C2),2)*3',
    );
    expect(withArgs('=IF(A1;1;2)', 1, ['B1', '', '3'])).toBe('=IF(B1;;3)');
    expect(withArgs('=SUM(', 1, ['A1'])).toBe('=SUM(A1)');
  });

  it('quotes words and nothing else', () => {
    expect(['Hà Nội', 'abc'].every(needsQuotes)).toBe(true);
    expect(['12', '"x"', 'A1:B2', 'A1>3', '=x', '', 'SUM(A1)'].some(needsQuotes)).toBe(false);
    expect(relativeRef("='A$'!$B$2:$C$3")).toBe("'A$'!B2:C3");
  });
});

describe('arguments of a function', () => {
  const names = (fn: string, typed: number, n: number) =>
    Array.from({ length: n }, (_, i) => paramAt(functionInfo(fn)!, i, typed)?.name);

  it('numbers the repeating ones and keeps the last one last', () => {
    expect(names('SUM', 0, 3)).toEqual(['number1', 'number2', 'number3']);
    expect(names('SUMIFS', 0, 7)).toEqual([
      'sum_range',
      'criteria_range1',
      'criteria1',
      'criteria_range2',
      'criteria2',
      'criteria_range3',
      'criteria3',
    ]);
    expect(names('LET', 0, 4)).toEqual(['name1', 'name_value1', 'calculation', 'name2']);
    expect(names('LET', 5, 5)[4]).toBe('calculation');
    expect(names('PI', 0, 1)).toEqual([undefined]);
    expect(names('ROUND', 0, 3)).toEqual(['number', 'digits', undefined]);
  });

  it('shows one group more than was typed', () => {
    const count = (fn: string, args: string[]) => boxCount(functionInfo(fn), args);
    expect(count('SUM', [])).toBe(2);
    expect(count('SUM', ['1', '2'])).toBe(3);
    expect(count('SUMIFS', ['a', 'b', 'c', 'd', 'e'])).toBe(7);
    expect(count('ROUND', ['1'])).toBe(2);
    expect(count('PI', [])).toBe(0);
    expect(boxCount(undefined, ['1'])).toBe(2);
  });

  it('has a help text for every function and argument in both languages', () => {
    let n = 0;
    for (const locale of ['en-US', 'vi-VN'] as const) {
      const own = createI18n(locale);
      for (const f of describedFunctions()) {
        n++;
        expect(own.exists(descriptionKey(f.name)), f.name).toBe(true);
        for (const p of [...f.fixed, ...f.tail])
          expect(own.exists(`sheetFnHelp.arg.${helpKey(p.name)}`), p.name).toBe(true);
      }
    }
    expect(n).toBeGreaterThan(1000);
    expect(argKind('number1')).toBe('number');
    expect(argKind('criteria_range2')).toBe('reference');
    expect(argKind('test1')).toBe('logical');
  });

  it('searches names first, then what a function does, without marks', () => {
    const all = ['SUM', 'AVERAGE', 'DSUM'];
    const about: Record<string, string> = { AVERAGE: 'Trung bình cộng', SUM: 'Tổng', DSUM: '' };
    expect(searchFunctions(all, 'sum', (n) => about[n]!)).toEqual(['SUM', 'DSUM']);
    expect(searchFunctions(all, 'trung binh', (n) => about[n]!)).toEqual(['AVERAGE']);
  });
});

describe('functions of the workbook', () => {
  afterEach(() => keepUserFunctions([]));
  it('are found whatever the case and keep the names of their parameters', () => {
    keepUserFunctions([{ name: 'Diện_tích', args: ['number', 'cao'], text: 'Rộng nhân cao' }]);
    const vi = createI18n('vi-VN');
    const t = (k: string) => vi.t(k);
    expect(userFunctions()).toEqual(['Diện_tích']);
    expect(about(t, 'DIỆN_TÍCH')).toBe('Rộng nhân cao');
    expect(callsOf('=1+diện_tích(2;3)').map((c) => [c.name, c.args])).toEqual([
      ['DIỆN_TÍCH', ['2', '3']],
    ]);
    expect(argumentHint('diện_tích', 1)?.args.map((a) => a.current)).toEqual([false, true]);
  });

  it('have a category of their own when there are any', async () => {
    const query = () => Promise.resolve({ names: ['ABS', 'SUM'] });
    const show = () =>
      render(
        <I18nextProvider i18n={i18n}>
          <InsertFunctionDialog query={query as never} onInsert={vi.fn()} onClose={vi.fn()} />
        </I18nextProvider>,
      );
    const none = show();
    expect(document.querySelector('option[value="user"]')).toBeNull();
    none.unmount();
    keepUserFunctions([{ name: 'Area', args: ['width', 'height'] }]);
    show();
    fireEvent.change(screen.getByTestId('insert-function-category'), {
      target: { value: 'user' },
    });
    await waitFor(() =>
      expect(screen.getByTestId('insert-function-about').textContent).toContain(
        'Area(width, height)',
      ),
    );
  });

  it('argument names follow the language, their brackets and numbers stay', () => {
    const vi = createI18n('vi-VN');
    const t = (k: string) => vi.t(k);
    expect(['lookup_value', '[number2]', '…', 'a1_style'].map((w) => argumentWord(t, w))).toEqual([
      'giá_trị_tra_cứu',
      '[số2]',
      '…',
      'kiểu_A1',
    ]);
    for (const f of describedFunctions()) {
      const words = [...f.fixed, ...f.tail].map((p) => argumentWord(t, p.name));
      expect(new Set(words).size, f.name).toBe(words.length);
      expect(words.join(), f.name).not.toContain('sheetFnHelp');
    }
  });
});

describe('Function Arguments', () => {
  const VALUES: Record<string, string> = {
    A1: '4',
    '"abc"': '"abc"',
    'SUM(A1,"abc")': '4',
    '=1+SUM(A1,"abc")': '5',
  };
  const setup = (text: string, from: number) => {
    const exec = vi.fn((c: { cmd: string; formula?: string }) => {
      if (c.cmd === 'functionList') return Promise.resolve({ names: ['ABS', 'SUM'] });
      if (c.cmd === 'checkFormula')
        return Promise.resolve({
          error: c.formula!.includes('*)') ? { message: 'x', pos: 1 } : null,
        });
      const value = VALUES[c.formula!];
      return Promise.resolve(
        value === undefined
          ? { ok: !c.formula!.includes('*'), value: '#NAME?', error: true }
          : { ok: true, value, error: false },
      );
    });
    const calls = { onOk: vi.fn(), onClose: vi.fn(), onText: vi.fn() };
    const pick = vi.fn(() => Promise.resolve('=$B$2:$B$9'));
    render(
      <I18nextProvider i18n={i18n}>
        <FunctionArgumentsDialog
          host={{ exec } as unknown as SheetHost}
          target={{ text, from, sheet: 0, row: 0, col: 0 }}
          decimal="."
          pick={pick}
          {...calls}
        />
      </I18nextProvider>,
    );
    return { exec, pick, ...calls };
  };
  const box = (i: number) => screen.getByTestId<HTMLInputElement>(`function-arg-${String(i)}`);

  it('shows the arguments with live values and writes the formula', async () => {
    const { onOk, onText } = setup('=1+SUM(A1)', 3);
    expect(box(0).value).toBe('A1');
    await waitFor(() => expect(screen.getByTestId('function-value-0').textContent).toBe('= 4'));
    fireEvent.focus(box(1));
    expect(screen.getByTestId('function-help').textContent).toContain('number2');
    fireEvent.change(box(1), { target: { value: 'abc' } });
    fireEvent.blur(box(1));
    await waitFor(() => expect(box(1).value).toBe('"abc"'));
    expect(box(2).value).toBe('');
    await waitFor(() => expect(screen.getByTestId('function-result').textContent).toContain('5'));
    expect(screen.getByTestId('function-call-value').textContent).toBe('= 4');
    expect(onText).toHaveBeenLastCalledWith('=1+SUM(A1,"abc")');
    fireEvent.click(screen.getByTestId('function-arguments-ok'));
    await waitFor(() => expect(onOk).toHaveBeenCalledWith('=1+SUM(A1,"abc")'));
  });

  it('opens a function put into a box and goes back to the one around it', async () => {
    const { onOk } = setup('=IF()', 1);
    fireEvent.focus(box(1));
    fireEvent.change(screen.getByTestId('function-nest'), { target: { value: 'SUM' } });
    await waitFor(() => expect(screen.getByTestId('function-path-1').textContent).toBe('SUM'));
    fireEvent.change(box(0), { target: { value: 'A1' } });
    expect(screen.getByTestId('function-formula').textContent).toBe('=IF(,SUM(A1))');
    fireEvent.click(screen.getByTestId('function-path-0'));
    expect(box(1).value).toBe('SUM(A1)');
    fireEvent.focus(box(1));
    fireEvent.click(screen.getByTestId('function-open-nested'));
    expect(box(0).value).toBe('A1');
    fireEvent.click(screen.getByTestId('function-path-0'));
    fireEvent.change(box(0), { target: { value: 'A1' } });
    fireEvent.click(screen.getByTestId('function-arguments-ok'));
    await waitFor(() => expect(onOk).toHaveBeenCalledWith('=IF(A1,SUM(A1))'));
  });

  it('takes a range from the sheet, says what cannot be read, and Cancel changes nothing', async () => {
    const { onOk, onClose, pick } = setup('=ABS(A1)', 1);
    fireEvent.click(screen.getByRole('button', { name: /^Select a range on the sheet/ }));
    await waitFor(() => expect(box(0).value).toBe('B2:B9'));
    expect(pick).toHaveBeenCalledWith('number', 'A1', true);
    fireEvent.change(box(0), { target: { value: '2*' } });
    await waitFor(() =>
      expect(screen.getByTestId('function-value-0').textContent).toBe('= Invalid'),
    );
    fireEvent.click(screen.getByTestId('function-arguments-ok'));
    fireEvent.click(await screen.findByTestId('function-arguments-problem-ok'));
    expect(onOk).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onClose).toHaveBeenCalled();
  });

  it('says that a function takes no arguments', () => {
    setup('=PI()', 1);
    expect(screen.getByText('This function takes no arguments.')).toBeTruthy();
  });
});
