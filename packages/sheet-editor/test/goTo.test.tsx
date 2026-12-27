// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { SheetCommand, SheetHost, SheetTarget } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { GoToDialog, PlacesBefore, rangesFormula } from '../src/goTo';
import { MAX_COL, MAX_ROW } from '../src/grid';
import { showScroll } from '../src/places';

const cell = (row: number, col: number) => ({ r0: row, c0: col, r1: row, c1: col });

describe('places gone to', () => {
  it('writes a name of several ranges and of whole columns', () => {
    expect(rangesFormula('Sheet1', [cell(0, 0), { r0: 0, c0: 2, r1: 3, c1: 3 }])).toBe(
      '=Sheet1!$A$1,Sheet1!$C$1:$D$4',
    );
    expect(rangesFormula('My data', [{ r0: 0, c0: 0, r1: MAX_ROW, c1: 1 }])).toBe(
      "='My data'!$A:$B",
    );
    expect(rangesFormula('S', [{ r0: 2, c0: 0, r1: 6, c1: MAX_COL }])).toBe('=S!$3:$7');
  });

  it('remembers the last places, without the sheet that is shown', () => {
    const before = new PlacesBefore();
    for (const p of ['S!$A$1', "'My data'!$B$2", 'S!$C$3', 'S!$A$1', 'S!$D$4', 'S!$E$5'])
      before.add(p);
    expect(before.seenFrom('S')).toEqual(['$E$5', '$D$4', '$A$1', '$C$3']);
    expect(before.seenFrom('My data')[0]).toBe('S!$E$5');
  });
});

describe('how far a sheet scrolls to show cells', () => {
  /** Cells of 50 × 10 points behind headers of 30 × 20; a view of 10 × 20 cells. */
  const host = {
    rangeRect: vi.fn(async (_: unknown, r0: number, c0: number, r1: number, c1: number) => ({
      x: 30 + c0 * 50,
      y: 20 + r0 * 10,
      w: (c1 - c0 + 1) * 50,
      h: (r1 - r0 + 1) * 10,
    })),
  };
  const size = { w: 530, h: 220 };
  const sheet = { name: 'S', frozenRows: 0, frozenCols: 0, rtl: false };
  const go = (r: ReturnType<typeof cell>, x = 0, y = 0, s = sheet) =>
    showScroll(host, 0, s, r, { x, y }, size);

  it('scrolls the least', async () => {
    expect(await go(cell(5, 3))).toEqual({ x: 0, y: 0 });
    // The last row that fits.
    expect(await go(cell(99, 3))).toEqual({ x: 0, y: 800 });
    expect(await go(cell(5, 3), 0, 500)).toEqual({ x: 0, y: 50 });
    expect(await go(cell(5, 51))).toEqual({ x: 2100, y: 0 });
  });

  it('starts with the start of a range larger than the view, and leaves whole rows alone', async () => {
    expect(await go({ r0: 199, c0: 1, r1: 399, c1: 2 })).toEqual({ x: 0, y: 1990 });
    expect(await go({ r0: 0, c0: 80, r1: MAX_ROW, c1: 80 }, 0, 700)).toEqual({ x: 3550, y: 700 });
    expect(await go({ r0: 4, c0: 0, r1: 4, c1: MAX_COL }, 900, 0)).toEqual({ x: 900, y: 0 });
  });

  it('does not scroll for frozen cells', async () => {
    const frozen = { ...sheet, frozenRows: 2 };
    expect(await go(cell(1, 0), 0, 400, frozen)).toEqual({ x: 0, y: 400 });
    expect(await go(cell(3, 0), 0, 400, frozen)).toEqual({ x: 0, y: 10 });
  });
});

describe('Go To', () => {
  afterEach(cleanup);
  const show = (answer: SheetTarget) => {
    const calls: SheetCommand[] = [];
    const host = {
      exec: async (c: SheetCommand) => {
        calls.push(c);
        return c.cmd === 'names' ? [{ name: 'Tax' }, { name: 'Sales' }] : answer;
      },
    } as unknown as SheetHost;
    const onGo = vi.fn();
    const onClose = vi.fn();
    render(
      <I18nextProvider i18n={createI18n('en-US')}>
        <GoToDialog
          host={host}
          sheet={0}
          at={{ row: 4, col: 1 }}
          before={['$A$1']}
          fail={vi.fn()}
          onGo={onGo}
          onSpecial={vi.fn()}
          onClose={onClose}
        />
      </I18nextProvider>,
    );
    return { calls, onGo, onClose };
  };
  const field = () => screen.getByTestId('goto-ref') as HTMLInputElement;

  it('offers the way back, then the names, and goes to several ranges', async () => {
    const ranges = [cell(0, 0), cell(2, 2)];
    const { calls, onGo, onClose } = show({ sheet: 1, ranges });
    expect(field().value).toBe('$A$1');
    await screen.findByText('Sales');
    expect(
      [...screen.getByTestId('goto-list').querySelectorAll('option')].map((o) => o.text),
    ).toEqual(['$A$1', 'Sales', 'Tax']);
    fireEvent.change(field(), { target: { value: 'A1,C3' } });
    fireEvent.click(screen.getByTestId('goto-ok'));
    await waitFor(() => expect(onGo).toHaveBeenCalledWith(1, ranges));
    expect(onClose).toHaveBeenCalled();
    expect(calls).toContainEqual({ cmd: 'goTo', sheet: 0, text: 'A1,C3', row: 4, col: 1 });
  });

  it('says why a text leads nowhere and stays open', async () => {
    const { onGo, onClose } = show({ not: 'hidden' });
    fireEvent.click(screen.getByTestId('goto-ok'));
    expect((await screen.findByTestId('goto-error')).textContent).toContain('hidden sheet');
    expect(onGo).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
  });
});
