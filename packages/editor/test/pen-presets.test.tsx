// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { DesignState } from '@blueoffice/platform';
import { cleanup, fireEvent, render, waitFor } from '@testing-library/react';
import { afterEach, expect, it, vi } from 'vitest';
import { ThemeColorsScope, useThemeSource } from '../src/DocColorPalette';
import { PenPresets } from '../src/TableBorderPen';

afterEach(cleanup);

const COLORS = ['FFFFFF', '000000', 'EEEEEE', '222222', 'AA0001', 'AA0002', 'AA0003', 'AA0004'];
const design = {
  themeColors: [...COLORS, 'AA0005', 'AA0006'].map((hex) => ['', hex]),
} as unknown as DesignState;
const load = () => Promise.resolve(design);

function Theme() {
  useThemeSource(load);
  return null;
}

it('Border Styles has the accents of the theme beside black', async () => {
  const onPick = vi.fn();
  const onSample = vi.fn();
  const { container } = render(
    <I18nextProvider i18n={createI18n('en-US')}>
      <ThemeColorsScope>
        <Theme />
        <PenPresets onPick={onPick} onSample={onSample} />
      </ThemeColorsScope>
    </I18nextProvider>,
  );
  await waitFor(() => expect(container.querySelectorAll('[data-choice]')).toHaveLength(28));
  fireEvent.click(container.querySelector('[data-choice="double:4:AA0002@accent2"]')!);
  expect(onPick).toHaveBeenCalledWith({ style: 'double', size: 4, color: 'AA0002@accent2' });
  fireEvent.click(container.querySelector('[data-command="table.borderSampler"]')!);
  expect(onSample).toHaveBeenCalled();
});
