// @vitest-environment happy-dom
import type { SlideAnimInfo } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { TableSizePicker } from '../src/officeFeel';
import { autoPreview, firstPosition, lastClick, setAutoPreview } from '../src/stagePreview';

afterEach(cleanup);

const at = (...clicks: number[]) => ({
  animations: clicks.map((click) => ({ click }) as SlideAnimInfo),
});

describe('Preview on the slide', () => {
  it('starts with the transition, the first effect or one click', () => {
    expect(firstPosition({ slide: 2, what: 'slide' }, at(1))).toEqual({
      slide: 2,
      click: 0,
      enter: 'transition',
    });
    expect(firstPosition({ slide: 2, what: 'effects' }, at(1, 2)).click).toBe(1);
    expect(firstPosition({ slide: 2, what: 'effects' }, at(0, 1)).click).toBe(0);
    expect(firstPosition({ slide: 2, what: 3 }, at(1, 2, 3))).toEqual({
      slide: 2,
      click: 3,
      enter: 'click',
    });
  });

  it('ends after the transition, the click picked or every click', () => {
    expect(lastClick('transition', 4)).toBe(0);
    expect(lastClick(2, 4)).toBe(2);
    expect(lastClick('effects', 4)).toBe(4);
  });

  it('remembers AutoPreview', () => {
    expect(autoPreview()).toBe(true);
    setAutoPreview(false);
    expect(autoPreview()).toBe(false);
    setAutoPreview(true);
    expect(autoPreview()).toBe(true);
  });
});

describe('Insert › Table', () => {
  it('asks for the number of columns and rows in a dialog', () => {
    const onPick = vi.fn();
    const onSheet = vi.fn();
    render(
      <I18nextProvider i18n={createI18n('en-US')}>
        <TableSizePicker anchor={null} onPick={onPick} onSheet={onSheet} onClose={vi.fn()} />
      </I18nextProvider>,
    );
    fireEvent.click(screen.getByTestId('table-insert-sheet'));
    expect(onSheet).toHaveBeenCalled();
    fireEvent.click(screen.getByTestId('table-insert-dialog'));
    fireEvent.change(screen.getByTestId('table-cols'), { target: { value: '7' } });
    fireEvent.change(screen.getByTestId('table-rows'), { target: { value: '200' } });
    fireEvent.click(screen.getByTestId('table-insert-typed'));
    expect(onPick).toHaveBeenCalledWith(75, 7);
  });
});
