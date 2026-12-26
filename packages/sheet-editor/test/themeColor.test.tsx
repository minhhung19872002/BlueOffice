// @vitest-environment happy-dom
import type { SheetHost } from '@blueoffice/platform';
import { MoreColorsHost, type ThemeColors } from '@blueoffice/ui';
import { cleanup, fireEvent, render, renderHook, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  colorText,
  hexOf,
  pickedColor,
  SheetColorDrop,
  SheetThemeContext,
  useSheetTheme,
} from '../src/themeColor';

const THEME: ThemeColors = {
  bg1: 'FFFFFF',
  tx1: '000000',
  bg2: 'EEECE1',
  tx2: '1F497D',
  accent1: '4F81BD',
  accent2: 'C0504D',
  accent3: '9BBB59',
  accent4: '8064A2',
  accent5: '4BACC6',
  accent6: 'F79646',
};

afterEach(cleanup);

describe('colours of cells', () => {
  it('write a theme colour as index and tint and read it back', () => {
    expect(colorText({ rgb: '95B3D7', slot: 'accent1', lum: 40 })).toBe('95B3D7@4,0.4');
    expect(colorText({ rgb: 'FF0000' })).toBe('FF0000');
    expect(colorText(null)).toBe('');
    expect(pickedColor('95B3D7@4,0.4')).toEqual({ rgb: '95B3D7', slot: 'accent1', lum: 40 });
    expect(pickedColor('4F81BD@4,0')).toEqual({ rgb: '4F81BD', slot: 'accent1' });
    expect(pickedColor('')).toBeNull();
    expect(hexOf('95B3D7@4,0.4')).toBe('95B3D7');
  });

  it('come from the theme of the workbook, and a swatch keeps its theme colour', async () => {
    const exec = vi.fn(async () => THEME);
    const { result } = renderHook(() => useSheetTheme({ exec } as unknown as SheetHost, 1));
    await waitFor(() => expect(result.current).toEqual(THEME));
    const onChange = vi.fn();
    const { container } = render(
      <SheetThemeContext.Provider value={THEME}>
        <SheetColorDrop value="C0504D" onChange={onChange} testId="box" label="Color" />
      </SheetThemeContext.Provider>,
    );
    fireEvent.click(screen.getByTestId('box'));
    // The colour of the cell, as drawn, marks the theme's swatch.
    expect(container.querySelector('[data-color="accent2"]')?.getAttribute('aria-pressed')).toBe(
      'true',
    );
    fireEvent.click(container.querySelector('[data-color="accent1"]')!);
    expect(onChange).toHaveBeenLastCalledWith('4F81BD@4,0');
    expect(screen.queryByTestId('box-palette')).toBeNull();
    fireEvent.click(screen.getByTestId('box'));
    fireEvent.click(container.querySelector('[data-color="auto"]')!);
    expect(onChange).toHaveBeenLastCalledWith(null);
  });

  it('offer More Colors after the box has closed', async () => {
    render(
      <>
        <SheetColorDrop value={null} onChange={vi.fn()} testId="box" label="Color" />
        <MoreColorsHost t={(k) => k} />
      </>,
    );
    fireEvent.click(screen.getByTestId('box'));
    fireEvent.click(screen.getByTestId('box-palette-more'));
    expect(screen.queryByTestId('box-palette')).toBeNull();
    expect(await screen.findByRole('dialog')).toBeTruthy();
  });
});
