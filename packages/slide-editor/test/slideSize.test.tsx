// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  FitDialog,
  kindOf,
  presetSize,
  shrinks,
  SlideSizeDialog,
  type SlidePageSetup,
} from '../src/slideSize';

const i18n = createI18n('en-US');
const wide: SlidePageSetup = { cx: 12_192_000, cy: 6_858_000, sizeKind: null };

const open = (setup: SlidePageSetup) => {
  const onApply = vi.fn();
  render(
    <I18nextProvider i18n={i18n}>
      <SlideSizeDialog setup={setup} onClose={() => {}} onApply={onApply} />
    </I18nextProvider>,
  );
  return onApply;
};
/** Typed and settled, as leaving the field does. */
const type = (id: string, value: string) => {
  const el = screen.getByTestId(id);
  fireEvent.input(el, { target: { value } });
  fireEvent.blur(el);
};
const ok = () => fireEvent.click(screen.getByTestId('slide-size-ok'));

describe('slide size', () => {
  afterEach(cleanup);

  it('shows a size under its named type, turned or not', () => {
    expect(kindOf(wide)).toBe('widescreen');
    expect(kindOf({ cx: 9_144_000, cy: 6_858_000, sizeKind: 'overhead' })).toBe('overhead');
    expect(kindOf({ cx: 6_858_000, cy: 9_144_000, sizeKind: 'letter' })).toBe('letter');
    expect(kindOf({ cx: 9_144_000, cy: 6_858_000 })).toBe('screen4x3');
    expect(kindOf({ cx: 5_000_000, cy: 6_858_000 })).toBe('custom');
  });

  it('asks only when content has to become smaller', () => {
    const standard = presetSize(wide, 'standard')!;
    expect(standard).toEqual({
      cmd: 'setSlideSize',
      cx: 9_144_000,
      cy: 6_858_000,
      kind: 'screen4x3',
      mode: 'fit',
    });
    expect(shrinks(wide, standard)).toBe(true);
    expect(presetSize(wide, 'widescreen')).toBeNull();
    expect(shrinks(standard, wide)).toBe(false);
  });

  it('offers both ways for the content', () => {
    const onPick = vi.fn();
    render(
      <I18nextProvider i18n={i18n}>
        <FitDialog onClose={() => {}} onPick={onPick} />
      </I18nextProvider>,
    );
    fireEvent.click(screen.getByTestId('slide-size-scale'));
    fireEvent.click(screen.getByTestId('slide-size-fit'));
    expect(onPick.mock.calls).toEqual([['scale'], ['fit']]);
  });

  it('sends paper, first number and orientations in one command', () => {
    const onApply = open(wide);
    fireEvent.change(screen.getByTestId('slide-size-kind'), { target: { value: 'A4' } });
    fireEvent.click(screen.getByTestId('slide-way-portrait'));
    fireEvent.click(screen.getByTestId('notes-way-landscape'));
    type('slide-size-first', '5');
    ok();
    expect(onApply).toHaveBeenCalledWith({
      cmd: 'setSlideSize',
      cx: 6_858_000,
      cy: 9_906_000,
      kind: 'A4',
      mode: 'fit',
      firstNumber: 5,
      notesLandscape: true,
    });
  });

  it('takes a width of its own and refuses one out of range', () => {
    const onApply = open(wide);
    type('slide-size-width', '0.5');
    type('slide-size-width', '10');
    ok();
    expect(onApply).toHaveBeenCalledWith(
      expect.objectContaining({ cx: 9_144_000, cy: 6_858_000, kind: 'custom' }),
    );
  });
});
