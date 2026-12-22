// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { SlideFormatState } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import type { ReactElement } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  ParagraphDialog,
  paragraphChanges,
  paragraphChoiceOf,
} from '../src/formatDialogs';

afterEach(cleanup);

const i18n = createI18n('en-US');
const show = (ui: ReactElement) => render(<I18nextProvider i18n={i18n}>{ui}</I18nextProvider>);

const format = {
  align: 'left',
  lineSpacing: 1,
  size: 20,
  paragraph: { beforeText: 0, firstLine: 0, spaceBefore: null, spaceAfter: 6, lineExact: null },
} as SlideFormatState;

describe('Paragraph dialog', () => {
  it('sends only what changed', () => {
    const from = paragraphChoiceOf(format);
    expect(paragraphChanges(from, from, format)).toEqual([]);
    expect(paragraphChanges(from, { ...from, align: 'center', at: 1.5 }, format)).toEqual([
      { kind: 'align', align: 'center' },
      { kind: 'lineSpacing', value: 1.5 },
    ]);
    // Spacing in percent stays as it is when another value changes.
    expect(paragraphChanges(from, { ...from, special: 'hanging', by: 36 }, format)).toEqual([
      {
        kind: 'paragraph',
        values: {
          beforeText: 0,
          firstLine: -36,
          spaceBefore: null,
          spaceAfter: 6,
          lineExact: null,
        },
      },
    ]);
  });

  it('applies typed numbers', () => {
    const onApply = vi.fn();
    show(<ParagraphDialog format={format} onApply={onApply} onClose={() => undefined} />);
    const after = screen.getByTestId('paragraph-spaceAfter');
    fireEvent.change(after, { target: { value: '12' } });
    fireEvent.blur(after);
    fireEvent.click(screen.getByTestId('paragraph-ok'));
    expect(onApply).toHaveBeenCalledWith([
      {
        kind: 'paragraph',
        values: { beforeText: 0, firstLine: 0, spaceBefore: null, spaceAfter: 12, lineExact: null },
      },
    ]);
  });
});
