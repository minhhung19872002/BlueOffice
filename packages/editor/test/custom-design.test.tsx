// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { DesignState, EditCommand, EditResult } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactNode } from 'react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  CustomColorsDialog,
  CustomFontsDialog,
  CustomSpacingDialog,
  SaveStyleSetDialog,
} from '../src/CustomDesignDialogs';
import {
  DocumentStyleSetGallery,
  StyleSetPanel,
  ThemePartPanel,
} from '../src/PageBackgroundDialogs';
import { loadThemeSets, saveColorSet, saveFontSet } from '../src/themeSets';

beforeEach(() => localStorage.clear());
afterEach(cleanup);

const i18n = createI18n('en-US');
const wrap = (n: ReactNode) => render(<I18nextProvider i18n={i18n}>{n}</I18nextProvider>);

const palette =
  '000000 FFFFFF 111111 EEEEEE A1A1A1 A2A2A2 A3A3A3 A4A4A4 A5A5A5 A6A6A6 0000F1 0000F2'.split(' ');
const design = {
  theme: 'ocean',
  themes: [{ id: 'ocean', colors: palette, major: 'Cambria', minor: 'Calibri' }],
  themeColors: [['accent1', 'ABCDEF']],
  headingFont: 'Georgia',
  bodyFont: 'Verdana',
  headLooks: [60, 32, 28].map((size) => ({ size, bold: true, caps: false, spacing: 0 })),
} as unknown as DesignState;

function engine() {
  const sent: EditCommand[] = [];
  const run = vi.fn(async (c: EditCommand) => {
    if (c.cmd === 'design') return { design } as unknown as EditResult;
    sent.push(c);
    return null;
  });
  return { run, sent };
}

describe('Customize Colors', () => {
  it('starts with the colours of the document and keeps the new ones under a name', async () => {
    const { run, sent } = engine();
    wrap(<CustomColorsDialog run={run} onClose={vi.fn()} />);
    const accent = screen.getByTestId<HTMLInputElement>('custom-color-accent1');
    await waitFor(() => expect(accent.value.toUpperCase()).toBe('#ABCDEF'));
    fireEvent.change(screen.getByTestId('custom-color-accent2'), { target: { value: '#123456' } });
    fireEvent.click(screen.getByTestId('custom-colors-ok'));
    const colors = [...palette];
    colors[4] = 'ABCDEF';
    colors[5] = '123456';
    expect(sent).toEqual([{ cmd: 'applyThemeParts', colors, name: 'Custom 1' }]);
    expect(loadThemeSets().colors).toEqual([{ name: 'Custom 1', colors }]);
  });
});

describe('Customize Fonts', () => {
  it('keeps a pair of fonts under a name', async () => {
    const { run, sent } = engine();
    wrap(<CustomFontsDialog run={run} fonts={['Arial', 'Tahoma']} onClose={vi.fn()} />);
    const heading = screen.getByTestId<HTMLSelectElement>('custom-fonts-heading');
    await waitFor(() => expect(heading.value).toBe('Georgia'));
    fireEvent.change(heading, { target: { value: 'Tahoma' } });
    fireEvent.change(screen.getByTestId('custom-fonts-name'), { target: { value: 'Reports' } });
    fireEvent.click(screen.getByTestId('custom-fonts-ok'));
    expect(sent).toEqual([
      { cmd: 'applyThemeParts', major: 'Tahoma', minor: 'Verdana', name: 'Reports' },
    ]);
    expect(loadThemeSets().fonts).toHaveLength(1);
  });
});

describe('own sets in the galleries', () => {
  it('come first and can be deleted', async () => {
    saveColorSet({ name: 'Mine', colors: palette });
    saveFontSet({ name: 'Pair', major: 'Arial', minor: 'Tahoma' });
    const { run, sent } = engine();
    wrap(<ThemePartPanel part="fonts" run={run} close={vi.fn()} onCustom={vi.fn()} />);
    fireEvent.click((await screen.findByText('Pair')).closest('button')!);
    expect(sent).toEqual([
      { cmd: 'applyThemeParts', major: 'Arial', minor: 'Tahoma', name: 'Pair' },
    ]);
    cleanup();
    const onCustom = vi.fn();
    wrap(<ThemePartPanel part="colors" run={run} close={vi.fn()} onCustom={onCustom} />);
    fireEvent.click(await screen.findByLabelText('Delete Mine'));
    expect(screen.queryByText('Mine')).toBeNull();
    expect(loadThemeSets().colors).toEqual([]);
    fireEvent.click(screen.getByText('Customize Colors…'));
    expect(onCustom).toHaveBeenCalled();
  });
});

describe('Paragraph Spacing', () => {
  it('goes back to the default and opens its dialog', () => {
    const { run, sent } = engine();
    const onCustom = vi.fn();
    wrap(<StyleSetPanel run={run} close={vi.fn()} onCustom={onCustom} />);
    fireEvent.click(screen.getByText('Default'));
    expect(sent).toEqual([{ cmd: 'setDefaultSpacing' }]);
    fireEvent.click(screen.getByText('Custom Paragraph Spacing…'));
    expect(onCustom).toHaveBeenCalled();
  });

  it('takes points and lines', () => {
    const { run, sent } = engine();
    wrap(<CustomSpacingDialog run={run} onClose={vi.fn()} />);
    fireEvent.change(screen.getByTestId('custom-spacing-after'), { target: { value: 'x' } });
    expect(screen.getByTestId<HTMLButtonElement>('custom-spacing-ok').disabled).toBe(true);
    fireEvent.change(screen.getByTestId('custom-spacing-after'), { target: { value: '7,5' } });
    fireEvent.click(screen.getByTestId('custom-spacing-ok'));
    expect(sent).toEqual([{ cmd: 'setDefaultSpacing', before: 0, after: 150, line: 276 }]);
  });
});

describe('own style sets', () => {
  it('are saved from the document, applied and deleted; the menu also resets', async () => {
    const { run, sent } = engine();
    wrap(<SaveStyleSetDialog run={run} onClose={vi.fn()} />);
    const ok = screen.getByTestId<HTMLButtonElement>('save-style-set-ok');
    await waitFor(() => expect(ok.disabled).toBe(false));
    fireEvent.click(ok);
    cleanup();
    const onSave = vi.fn();
    wrap(<DocumentStyleSetGallery run={run} disabled={false} compact onSave={onSave} />);
    const open = () => fireEvent.click(screen.getByTestId('document-style-sets'));
    open();
    fireEvent.click(await screen.findByLabelText('Custom 1'));
    expect(sent).toEqual([{ cmd: 'applyHeadLooks', heads: design.headLooks }]);
    open();
    fireEvent.click(await screen.findByText('Reset to the Standard Style Set'));
    expect(sent[1]).toEqual({ cmd: 'applyDocumentStyleSet', id: 'standard' });
    open();
    fireEvent.click(await screen.findByLabelText('Delete Custom 1'));
    expect(loadThemeSets().styles).toEqual([]);
    fireEvent.click(screen.getByText('Save as a New Style Set…'));
    expect(onSave).toHaveBeenCalled();
  });
});
