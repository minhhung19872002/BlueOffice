// @vitest-environment happy-dom
/** The font boxes: the list previews on the cells, a choice applies once. */
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { CellPreviewContext } from '../src/cellPreview';
import {
  FontNameBox,
  FontSizeBox,
  SheetFontsContext,
  ThemeFontsContext,
  type ThemeFonts,
} from '../src/fontBoxes';

afterEach(cleanup);

const setup = (theme: ThemeFonts | null = null) => {
  const calls = { show: vi.fn(), name: vi.fn(), size: vi.fn(), done: vi.fn() };
  render(
    <I18nextProvider i18n={createI18n('en-US')}>
      <CellPreviewContext.Provider value={calls.show}>
        <SheetFontsContext.Provider value={['Arial', 'Calibri', 'Tahoma']}>
          <ThemeFontsContext.Provider value={theme}>
            <FontNameBox
              value="Calibri"
              preview={(style) => ({ cmd: 'names', ...style }) as never}
              onApply={calls.name}
              onDone={calls.done}
            />
            <FontSizeBox
              value={11}
              preview={(fontSize) => ({ cmd: 'names', fontSize }) as never}
              onApply={calls.size}
              onDone={calls.done}
            />
          </ThemeFontsContext.Provider>
        </SheetFontsContext.Provider>
      </CellPreviewContext.Provider>
    </I18nextProvider>,
  );
  return calls;
};

it('the pointer previews, leaving ends it, a click applies', () => {
  const calls = setup();
  fireEvent.mouseDown(screen.getByTestId('sheet-font-name-open'));
  const option = (n: string) => screen.getByRole('option', { name: n });
  expect(option('Calibri').getAttribute('aria-selected')).toBe('true');
  fireEvent.mouseEnter(option('Tahoma'));
  expect(calls.show).toHaveBeenLastCalledWith({ cmd: 'names', fontName: 'Tahoma' });
  // The font the cells have needs no preview.
  fireEvent.mouseEnter(option('Calibri'));
  expect(calls.show).toHaveBeenLastCalledWith(null);
  fireEvent.click(option('Arial'));
  expect(calls.name).toHaveBeenCalledExactlyOnceWith({ fontName: 'Arial' });
  expect(screen.queryByRole('listbox')).toBeNull();
  expect(calls.done).toHaveBeenCalledOnce();
});

it('the arrow keys preview, Escape puts everything back, Enter applies', () => {
  const calls = setup();
  const box = screen.getByTestId<HTMLInputElement>('sheet-font-size');
  fireEvent.keyDown(box, { key: 'ArrowDown' });
  fireEvent.keyDown(box, { key: 'ArrowDown' });
  expect(calls.show).toHaveBeenLastCalledWith({ cmd: 'names', fontSize: 12 });
  expect(box.value).toBe('12');
  fireEvent.keyDown(box, { key: 'Escape' });
  expect(calls.show).toHaveBeenLastCalledWith(null);
  expect(box.value).toBe('11');
  expect(calls.size).not.toHaveBeenCalled();
  fireEvent.change(box, { target: { value: '13,5' } });
  fireEvent.keyDown(box, { key: 'Enter' });
  expect(calls.size).toHaveBeenCalledExactlyOnceWith(13.5);
  fireEvent.change(box, { target: { value: 'big' } });
  fireEvent.keyDown(box, { key: 'Enter' });
  expect(calls.size).toHaveBeenCalledOnce();
});

it('the fonts of the theme head the list and follow the theme', () => {
  const calls = setup({ major: 'Cambria', minor: 'Calibri' });
  fireEvent.mouseDown(screen.getByTestId('sheet-font-name-open'));
  expect(screen.getAllByRole('option').map((o) => o.textContent)).toEqual([
    'Cambria (Headings)',
    'Calibri (Body)',
    'Arial',
    'Calibri',
    'Tahoma',
  ]);
  fireEvent.click(screen.getByRole('option', { name: 'Cambria (Headings)' }));
  expect(calls.name).toHaveBeenCalledExactlyOnceWith({ fontName: 'Cambria', fontScheme: 'major' });
});
