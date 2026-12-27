// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { SlideCommand, SlideDesignInfo } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  allColors,
  customDesign,
  forget,
  keepColors,
  keepTheme,
  reloadCustomDesign,
} from '../src/customDesign';
import { ThemeSetDialogs, type ThemeSetEdit } from '../src/themeDialogs';

const scheme = Array.from({ length: 12 }, (_, i) => `0000${(16 + i).toString(16).toUpperCase()}`);
const design = {
  scheme,
  fontPair: ['Carlito', 'Tinos'],
  customColors: [],
} as unknown as SlideDesignInfo;

function open(edit: ThemeSetEdit) {
  const run = vi.fn<(cmd: SlideCommand) => void>();
  const onClose = vi.fn();
  render(
    <I18nextProvider i18n={createI18n('en-US')}>
      <ThemeSetDialogs
        edit={edit}
        design={design}
        fonts={['Carlito', 'Tinos']}
        palette={() => Promise.resolve(null)}
        run={run}
        onClose={onClose}
      />
    </I18nextProvider>,
  );
  return { run, onClose };
}

const name = () => screen.getByTestId<HTMLInputElement>('theme-set-name');

describe('theme colours and fonts of one’s own', () => {
  beforeEach(() => {
    localStorage.clear();
    reloadCustomDesign();
  });
  afterEach(cleanup);

  it('saves the colours under a name, on the device and on the theme', () => {
    const { run, onClose } = open({ kind: 'colors' });
    expect(name().value).toBe('Custom 1');
    fireEvent.change(name(), { target: { value: ' House ' } });
    fireEvent.click(screen.getByTestId('theme-set-save'));
    expect(run).toHaveBeenCalledWith({ cmd: 'setThemeParts', colors: scheme, name: 'House' });
    expect(onClose).toHaveBeenCalled();
    reloadCustomDesign();
    expect(customDesign().colors).toEqual([{ name: 'House', colors: scheme }]);
  });

  it('needs a name and both typefaces', () => {
    const { run } = open({ kind: 'fonts' });
    const save = screen.getByTestId<HTMLButtonElement>('theme-set-save');
    fireEvent.change(screen.getByTestId('theme-font-minor'), { target: { value: ' ' } });
    expect(save.disabled).toBe(true);
    fireEvent.change(screen.getByTestId('theme-font-minor'), { target: { value: 'Caladea' } });
    fireEvent.change(name(), { target: { value: '' } });
    expect(save.disabled).toBe(true);
    fireEvent.change(name(), { target: { value: 'Pair' } });
    fireEvent.keyDown(name(), { key: 'Enter' });
    expect(run).toHaveBeenCalledWith({
      cmd: 'setThemeParts',
      fonts: ['Carlito', 'Caladea'],
      name: 'Pair',
    });
  });

  it('keeps the place of a set that is renamed, and shows one of the deck once', () => {
    keepColors({ name: 'A', colors: scheme });
    keepColors({ name: 'B', colors: scheme });
    keepColors({ name: 'C', colors: scheme }, 'A');
    expect(customDesign().colors.map((x) => x.name)).toEqual(['C', 'B']);
    const deck = [
      { name: 'B', colors: scheme },
      { name: 'D', colors: scheme },
    ];
    expect(allColors(deck, customDesign().colors).map((x) => x.name)).toEqual(['C', 'B', 'D']);
    forget('colors', 'C');
    expect(customDesign().colors.map((x) => x.name)).toEqual(['B']);
  });

  it('does not fill the storage with a theme of large pictures', () => {
    const look = { colors: [], fonts: null };
    expect(keepTheme({ name: 'Big', file: 'A'.repeat(500_000), look })).toBe(false);
    expect(keepTheme({ name: 'Small', file: 'AAAA', look })).toBe(true);
    expect(customDesign().themes.map((x) => x.name)).toEqual(['Small']);
  });
});
