// @vitest-environment happy-dom
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import en from '../../i18n/src/locales/en-US.json';
import {
  MoreColorsHost,
  Popover,
  ThemeColorPalette,
  clearRecentColors,
  colorName,
  drawingLum,
  parseHex,
  parseWordColor,
  shade,
  sheetColor,
  themeRows,
  wordColor,
  type PickedColor,
  type ThemeColors,
} from '../src';

const theme: ThemeColors = {
  bg1: 'FFFFFF',
  tx1: '000000',
  bg2: 'E7E6E6',
  tx2: '44546A',
  accent1: '4472C4',
  accent2: 'ED7D31',
  accent3: 'A5A5A5',
  accent4: 'FFC000',
  accent5: '5B9BD5',
  accent6: '70AD47',
};

/** The texts of the locale file, as the editors give them. */
const t = (key: string, values: Record<string, string | number> = {}) => {
  let at: unknown = en;
  for (const k of key.split('.')) at = (at as Record<string, unknown>)[k];
  if (typeof at !== 'string') throw new Error(`no text ${key}`);
  return at.replace(/\{\{(\w+)\}\}/g, (_, k: string) => String(values[k]));
};

afterEach(() => {
  cleanup();
  clearRecentColors();
});

const swatch = (id: string) => document.querySelector<HTMLElement>(`[data-color="${id}"]`)!;

describe('colours of a theme', () => {
  it('variants are the colours the word processor stores for them', () => {
    // Observed: Accent 1 of this theme and its five variants (w:color val beside themeTint/Shade).
    expect(themeRows(theme).map((r) => r[4]!.rgb)).toEqual([
      '4472C4',
      'D9E2F3',
      'B4C6E7',
      '8EAADB',
      '2F5496',
      '1F3864',
    ]);
    expect(shade('000000', 50)).toBe('7F7F7F');
    expect(shade('FFFFFF', -5)).toBe('F2F2F2');
  });

  it('is written for each file format', () => {
    const c: PickedColor = { rgb: 'B4C6E7', slot: 'accent1', lum: 60 };
    expect(wordColor(c)).toBe('B4C6E7@accent1+66');
    expect(wordColor({ rgb: '2F5496', slot: 'accent1', lum: -25 })).toBe('2F5496@accent1-BF');
    expect(wordColor({ rgb: 'C00000' })).toBe('C00000');
    expect(sheetColor(c)).toEqual({ theme: 4, tint: 0.6 });
    expect(sheetColor({ rgb: 'C00000' })).toEqual({ rgb: 'C00000' });
    expect(drawingLum(c)).toEqual({ lumMod: 40, lumOff: 60 });
    expect(drawingLum({ ...c, lum: -25 })).toEqual({ lumMod: 75 });
  });

  it('every colour of the grid survives its text', () => {
    for (const c of themeRows(theme).flat()) expect(parseWordColor(wordColor(c))).toEqual(c);
    expect(parseWordColor('0563C1@hyperlink')).toEqual({ rgb: '0563C1' });
    expect(parseWordColor('auto')).toBeNull();
    expect(parseWordColor(null)).toBeNull();
  });

  it('has names', () => {
    expect(colorName({ rgb: 'B4C6E7', slot: 'accent1', lum: 60 }, t)).toBe(
      'Blue, Accent 1, 60% lighter',
    );
    expect(colorName({ rgb: 'FFFFFF', slot: 'bg1' }, t)).toBe('White, Background 1');
    expect(colorName({ rgb: 'C00000' }, t)).toBe('Red');
    expect(colorName({ rgb: '002060' }, t)).toBe('Dark Blue');
  });

  it('reads typed codes', () => {
    expect(parseHex(' #1d4f91 ')).toBe('1D4F91');
    expect(parseHex('abc')).toBe('AABBCC');
    expect(parseHex('12345')).toBeNull();
  });
});

describe('palette', () => {
  it('offers automatic, 60 theme colours, 10 standard ones and marks the colour in use', () => {
    const pick = vi.fn();
    render(
      <ThemeColorPalette
        t={t}
        theme={theme}
        none="automatic"
        value={{ rgb: 'B4C6E7', slot: 'accent1', lum: 60 }}
        onPick={pick}
      />,
    );
    expect(document.querySelectorAll('[data-color]').length).toBe(1 + 60 + 10);
    expect(swatch('accent1+60').getAttribute('aria-pressed')).toBe('true');
    // One stop for the Tab key: the colour in use.
    expect([...document.querySelectorAll('[tabindex="0"]')]).toEqual([swatch('accent1+60')]);
    fireEvent.click(swatch('accent2'));
    expect(pick).toHaveBeenLastCalledWith({ rgb: 'ED7D31', slot: 'accent2' });
    fireEvent.click(swatch('auto'));
    expect(pick).toHaveBeenLastCalledWith(null);
  });

  it('arrows move in the grid; the menu around it does not see them', () => {
    const outer = vi.fn();
    render(
      <div onKeyDown={outer}>
        <ThemeColorPalette t={t} theme={theme} none="automatic" onPick={() => {}} />
      </div>,
    );
    const key = (k: string) => fireEvent.keyDown(document.activeElement!, { key: k });
    const at = () => (document.activeElement as HTMLElement).dataset.color;
    swatch('auto').focus();
    key('ArrowDown');
    expect(at()).toBe('bg1');
    key('End');
    expect(at()).toBe('accent6');
    key('ArrowDown');
    expect(at()).toBe('accent6+80');
    key('ArrowRight');
    expect(at()).toBe('bg1-5');
    for (let i = 0; i < 5; i++) key('ArrowDown');
    expect(at()).toBe('C00000');
    key('ArrowDown');
    expect(document.activeElement?.textContent).toBe('More Colors…');
    expect(outer).not.toHaveBeenCalled();
  });
});

describe('More Colors', () => {
  const open = async (pick: (c: PickedColor | null) => void) => {
    render(
      <>
        <Popover trigger="A" label="Font colour" testId="fc">
          <ThemeColorPalette
            t={t}
            theme={theme}
            value={{ rgb: '4472C4', slot: 'accent1' }}
            onPick={pick}
            testId="pal"
          />
        </Popover>
        <MoreColorsHost t={t} />
      </>,
    );
    fireEvent.click(screen.getByTestId('fc'));
    fireEvent.click(screen.getByTestId('pal-more'));
    await screen.findByTestId('more-colors');
    expect(screen.queryByTestId('fc-panel')).toBeNull();
  };
  const field = (id: string) => screen.getByTestId<HTMLInputElement>(`more-colors-${id}`);

  it('numbers, code and lightness give the colour, which is offered again as a recent one', async () => {
    const pick = vi.fn();
    await open(pick);
    fireEvent.click(screen.getByTestId('more-colors-tab-custom'));
    expect(field('red').value).toBe('68');
    fireEvent.change(field('hex'), { target: { value: '#1d4f91' } });
    expect(field('green').value).toBe('79');
    fireEvent.change(field('model'), { target: { value: 'hsl' } });
    fireEvent.change(field('luminance'), { target: { value: '255' } });
    expect(field('hex').value).toBe('#FFFFFF');
    // The hue has not been lost in white.
    expect(field('hue').value).not.toBe('0');
    fireEvent.change(field('hex'), { target: { value: '1D4F91' } });
    fireEvent.click(screen.getByTestId('more-colors-ok'));
    expect(pick).toHaveBeenLastCalledWith({ rgb: '1D4F91' });
    await waitFor(() => expect(screen.queryByTestId('more-colors')).toBeNull());
    fireEvent.click(screen.getByTestId('fc'));
    expect(swatch('1D4F91')).not.toBeNull();
  });

  it('the honeycomb is walked with the arrows', async () => {
    const pick = vi.fn();
    await open(pick);
    const cells = screen.getAllByRole('radio');
    expect(cells.length).toBe(127 + 16);
    const white = cells[63]!;
    expect(white.getAttribute('data-color')).toBe('FFFFFF');
    expect(white.getAttribute('tabindex')).toBe('0');
    fireEvent.keyDown(white, { key: 'ArrowRight' });
    const next = document.activeElement!;
    expect(next.getAttribute('aria-checked')).toBe('true');
    fireEvent.click(screen.getByTestId('more-colors-ok'));
    expect(pick).toHaveBeenLastCalledWith({ rgb: next.getAttribute('data-color') });
  });
});
