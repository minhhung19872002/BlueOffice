// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type {
  SlideEditResult,
  SlideFormatState,
  SlidePaintPalette,
  SlideShapeFormat,
} from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import type { ReactElement } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { FormatShapePane } from '../src/format/FormatShapePane';
import {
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

  it('writes lengths in inches and turns off what does not apply', () => {
    const onApply = vi.fn();
    show(<ParagraphDialog format={format} onApply={onApply} onClose={() => undefined} />);
    const by = screen.getByTestId<HTMLInputElement>('paragraph-by');
    const at = screen.getByTestId<HTMLInputElement>('paragraph-at');
    expect([by.disabled, by.value, at.disabled, at.value]).toEqual([true, '', true, '']);
    fireEvent.change(screen.getByTestId('paragraph-special'), { target: { value: 'hanging' } });
    expect([by.disabled, by.value]).toEqual([false, '0.5']);
    fireEvent.change(screen.getByTestId('paragraph-spacing'), { target: { value: 'exactly' } });
    expect([at.disabled, at.value]).toEqual([false, '24']);
    fireEvent.click(screen.getByTestId('paragraph-ok'));
    expect(onApply.mock.calls[0]?.[0]).toMatchObject([
      { kind: 'paragraph', values: { firstLine: -36, lineExact: 24 } },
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
  const orange = { rgb: 'FF8800', transparency: 0 };
  const arrow = { kind: 'none', w: 'med', len: 'med' } as const;
  const shape: SlideShapeFormat = {
    id: 4,
    box: { x: 72, y: 72, w: 144, h: 72, rot: 0 },
    fill: { kind: 'solid', color: orange },
    line: {
      fill: { kind: 'none' },
      width: 1,
      dash: 'solid',
      cap: 'flat',
      join: 'round',
      head: arrow,
      tail: arrow,
    },
    effects: [],
    text: null,
    textBox: null,
    rotation3d: null,
    fillable: true,
    lineable: true,
  };
  const palette: SlidePaintPalette = {
    theme: [{ colors: [{ rgb: '4472C4', scheme: 'accent1', transparency: 0 }] }],
    patterns: [{ preset: 'pct5', tile: [128, 0, 0, 0, 8, 0, 0, 0] }],
  };
  const one = answer({ selection: [{ id: 4 }] as SlideEditResult['selection'] });
  const pane = (f: SlideShapeFormat = shape, pick: string | null = null) => {
    const run = vi.fn();
    show(
      <FormatShapePane
        edit={one}
        query={() => Promise.resolve(answer({ shapeFormat: f, paintPalette: palette }))}
        run={run}
        pickPicture={() => Promise.resolve(pick)}
      />,
    );
    return run;
  };

  it('sets the size in inches', async () => {
    const run = pane();
    fireEvent.click(await screen.findByTestId('format-page-size'));
    const w = screen.getByTestId<HTMLInputElement>('format-w');
    expect(w.value).toBe('2');
    fireEvent.change(w, { target: { value: '1' } });
    fireEvent.blur(w);
    expect(run).toHaveBeenCalledTimes(1);
    expect(run).toHaveBeenLastCalledWith({ cmd: 'setShapeBox', box: { ...shape.box, w: 72 } });
  });

  it('changes the kind of fill and outline', async () => {
    const run = pane();
    fireEvent.click(await screen.findByTestId('format-fill-none'));
    expect(run).toHaveBeenLastCalledWith({ cmd: 'setShapeFill', fill: { kind: 'none' } });
    fireEvent.click(screen.getByTestId('format-fill-gradient'));
    expect(run.mock.lastCall?.[0]).toMatchObject({
      cmd: 'setShapeFill',
      fill: { kind: 'gradient', stops: [{ pos: 0 }, { pos: 100 }] },
    });
    fireEvent.click(screen.getByTestId('format-fill-pattern'));
    expect(run.mock.lastCall?.[0]).toMatchObject({ fill: { kind: 'pattern', fg: orange } });
    const clear = screen.getByTestId('format-fill-transparency');
    fireEvent.change(clear, { target: { value: '30' } });
    fireEvent.blur(clear);
    expect(run).toHaveBeenLastCalledWith({
      cmd: 'setShapeFill',
      fill: { kind: 'solid', color: { ...orange, transparency: 30 } },
    });
    fireEvent.click(screen.getByTestId('format-section-line'));
    fireEvent.click(screen.getByTestId('format-line-solid'));
    expect(run.mock.lastCall?.[0]).toMatchObject({
      cmd: 'setShapeLine',
      line: { fill: { kind: 'solid', color: { scheme: 'accent1' } } },
    });
  });

  it('fills with a picture only once one is chosen', async () => {
    const without = pane();
    fireEvent.click(await screen.findByTestId('format-fill-picture'));
    await Promise.resolve();
    expect(without).not.toHaveBeenCalled();
    cleanup();
    const run = pane(shape, 'UE5H');
    fireEvent.click(await screen.findByTestId('format-fill-picture'));
    await waitFor(() =>
      expect(run.mock.lastCall?.[0]).toMatchObject({
        cmd: 'setShapeFill',
        fill: { kind: 'picture', data: 'UE5H' },
      }),
    );
  });

  it('adds an effect when one of its numbers is set', async () => {
    const run = pane();
    fireEvent.click(await screen.findByTestId('format-page-effects'));
    const size = screen.queryByTestId('format-softEdge-size');
    if (!size) fireEvent.click(screen.getByTestId('format-section-softEdge'));
    const field = screen.getByTestId('format-softEdge-size');
    fireEvent.change(field, { target: { value: '10' } });
    fireEvent.blur(field);
    expect(run).toHaveBeenLastCalledWith({
      cmd: 'setShapeEffect',
      effect: { kind: 'softEdge', size: 10 },
    });
  });

  it('keeps its keys from the shape on the slide', async () => {
    pane();
    const solid = await screen.findByTestId('format-fill-solid');
    const seen: string[] = [];
    const listen = (e: KeyboardEvent) => seen.push(e.key);
    window.addEventListener('keydown', listen);
    for (const key of ['ArrowRight', 'Enter', 'F6']) fireEvent.keyDown(solid, { key });
    fireEvent.keyDown(solid, { key: 's', ctrlKey: true });
    window.removeEventListener('keydown', listen);
    expect(seen).toEqual(['F6', 's']);
  });

  it('asks for a selected object', () => {
    const query = vi.fn(() => Promise.resolve(null));
    show(
      <FormatShapePane
        edit={answer({ selection: [] })}
        query={query}
        run={() => undefined}
        pickPicture={() => Promise.resolve(null)}
      />,
    );
    expect(screen.getByText('Select an object to format it.')).toBeTruthy();
    expect(query).not.toHaveBeenCalledWith({ cmd: 'shapeFormat' });
  });
});
