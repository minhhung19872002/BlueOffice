// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { SlideEditResult, SlideFormatState, SlideShapeFormat } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactElement } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  FormatShapePane,
  ParagraphDialog,
  ReplaceFontsDialog,
  paragraphChanges,
  paragraphChoiceOf,
} from '../src/formatDialogs';

afterEach(cleanup);

const i18n = createI18n('en-US');
const show = (ui: ReactElement) => render(<I18nextProvider i18n={i18n}>{ui}</I18nextProvider>);
const answer = (r: Partial<SlideEditResult>) => r as SlideEditResult;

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

it('Replace Fonts offers the fonts of the deck and asks again after a replacement', async () => {
  let used = ['Arimo', 'Tinos'];
  const query = vi.fn(() => Promise.resolve(answer({ fontsUsed: used })));
  const onReplace = vi.fn(() => {
    used = ['Arimo', 'Carlito'];
    return Promise.resolve();
  });
  show(
    <ReplaceFontsDialog
      fonts={['Carlito', 'Arimo']}
      current="Tinos"
      query={query}
      onReplace={onReplace}
      onClose={() => undefined}
    />,
  );
  const from = screen.getByTestId<HTMLSelectElement>('replace-fonts-from');
  await waitFor(() => expect(from.value).toBe('Tinos'));
  fireEvent.click(screen.getByTestId('replace-fonts-ok'));
  expect(onReplace).toHaveBeenCalledWith('Tinos', 'Carlito');
  await waitFor(() => expect(from.value).toBe('Arimo'));
});

describe('Format Shape pane', () => {
  const shape: SlideShapeFormat = {
    id: 4,
    box: { x: 72, y: 72, w: 144, h: 72, rot: 0 },
    fill: 'solid',
    fillColor: 'FF8800',
    line: 'none',
    lineColor: null,
    lineWidth: 1,
    fillable: true,
    lineable: true,
  };
  const one = answer({ selection: [{ id: 4 }] as SlideEditResult['selection'] });

  it('shows and sets numbers', async () => {
    const run = vi.fn();
    const query = () => Promise.resolve(answer({ shapeFormat: shape }));
    show(<FormatShapePane edit={one} query={query} run={run} />);
    const w = await screen.findByTestId<HTMLInputElement>('format-w');
    expect(w.value).toBe('5.08');
    fireEvent.change(w, { target: { value: '2.54' } });
    fireEvent.blur(w);
    expect(run).toHaveBeenLastCalledWith({ cmd: 'setShapeBox', box: { ...shape.box, w: 72 } });
    fireEvent.change(screen.getByTestId('format-fill'), { target: { value: 'none' } });
    expect(run).toHaveBeenLastCalledWith({ cmd: 'setFill', color: null });
    fireEvent.change(screen.getByTestId('format-line'), { target: { value: 'solid' } });
    expect(run).toHaveBeenLastCalledWith({ cmd: 'setLine', color: '4472C4' });
  });

  it('asks for one selected object', () => {
    const query = vi.fn();
    show(<FormatShapePane edit={answer({ selection: [] })} query={query} run={() => undefined} />);
    expect(screen.getByText('Select one object to format it.')).toBeTruthy();
    expect(query).not.toHaveBeenCalled();
  });
});
