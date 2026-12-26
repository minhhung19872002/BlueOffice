// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { DesignState } from '@blueoffice/platform';
import { cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  ColorPalette,
  ThemeColorsScope,
  colorTextName,
  cssColor,
  themeOf,
  useThemeSource,
  withTheme,
} from '../src/DocColorPalette';

afterEach(cleanup);
const i18n = createI18n('en-US');

const design: Partial<DesignState> = {
  pageColor: null,
  borders: null,
  watermark: null,
  themeColors: [
    ['background1', 'FFFFFF'],
    ['text1', '000000'],
    ['background2', 'E7E6E6'],
    ['text2', '44546A'],
    ['accent1', '4472C4'],
    ['accent2', 'ED7D31'],
    ['accent3', 'A5A5A5'],
    ['accent4', 'FFC000'],
    ['accent5', '5B9BD5'],
    ['accent6', '70AD47'],
  ],
};
const load = () => Promise.resolve(design as DesignState);

function Editor({ pick }: { pick: (c: string | null) => void }) {
  useThemeSource(load);
  return <ColorPalette kind="color" value="8EAADB@accent1+99" testId="p" onPick={pick} />;
}

describe('colours of a document', () => {
  it('the palette asks the document for its theme and picks theme references', async () => {
    const pick = vi.fn();
    render(
      <I18nextProvider i18n={i18n}>
        <ThemeColorsScope>
          <Editor pick={pick} />
        </ThemeColorsScope>
      </I18nextProvider>,
    );
    const at = (id: string) => document.querySelector<HTMLElement>(`[data-color="${id}"]`);
    await waitFor(() => expect(at('accent1+40')).not.toBeNull());
    expect(at('accent1+40')!.getAttribute('aria-pressed')).toBe('true');
    fireEvent.click(at('accent2-25')!);
    // The value of our formula (engine and picker alike); the reference is what counts.
    expect(pick).toHaveBeenLastCalledWith('C55911@accent2-BF');
    fireEvent.click(at('FF0000')!);
    expect(pick).toHaveBeenLastCalledWith('FF0000');
  });

  it('colour texts: with their reference, painted and named', () => {
    expect(withTheme('8EAADB', 'accent1+99')).toBe('8EAADB@accent1+99');
    expect(withTheme(null, 'accent1')).toBeNull();
    expect(cssColor('8EAADB@accent1+99')).toBe('#8EAADB');
    expect(cssColor(null, '#000')).toBe('#000');
    expect(colorTextName('C00000', i18n.t)).toBe('#C00000');
    expect(colorTextName('4472C4@accent1', i18n.t)).toBe('Blue, Accent 1');
    expect(themeOf({ ...design, themeColors: [] } as unknown as DesignState)).toBeNull();
  });
});
