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
import { BackgroundPane } from '../src/format/BackgroundPane';
import { FormatShapePane } from '../src/format/FormatShapePane';
import { cropOf, placeOf } from '../src/format/PicturePage';
import { withStop } from '../src/format/TabsDialog';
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

describe('Tabs', () => {
  it('keeps one stop at a place, by position', () => {
    const a = withStop([{ pos: 144, align: 'left' }], { pos: 72, align: 'right' });
    expect(withStop(a, { pos: 144.2, align: 'decimal' })).toEqual([
      { pos: 72, align: 'right' },
      { pos: 144.2, align: 'decimal' },
    ]);
  });

  it('sets and clears stops, applied with the Paragraph dialog', () => {
    const onApply = vi.fn();
    const f = { ...format, tabs: { stops: [{ pos: 36, align: 'left' }], every: 72 } };
    show(
      <ParagraphDialog
        format={f as SlideFormatState}
        onApply={onApply}
        onClose={() => undefined}
      />,
    );
    fireEvent.click(screen.getByTestId('paragraph-tabs'));
    fireEvent.click(screen.getByTestId('slide-tabs-clear'));
    expect(screen.getByTestId('slide-tabs-list').childElementCount).toBe(0);
    const pos = screen.getByTestId('slide-tabs-pos');
    fireEvent.change(pos, { target: { value: '2' } });
    fireEvent.blur(pos);
    fireEvent.click(screen.getByTestId('slide-tabs-right'));
    fireEvent.click(screen.getByTestId('slide-tabs-set'));
    fireEvent.click(screen.getByTestId('slide-tabs-ok'));
    expect(onApply).not.toHaveBeenCalled();
    fireEvent.click(screen.getByTestId('paragraph-ok'));
    expect(onApply).toHaveBeenCalledWith([
      { kind: 'tabs', values: { stops: [{ pos: 144, align: 'right' }], every: 72 } },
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
  const THREE_D: SlideShapeFormat['threeD'] = {
    top: { preset: 'none', width: 0, height: 0 },
    bottom: { preset: 'none', width: 0, height: 0 },
    depth: { size: 0 },
    contour: { size: 0 },
    material: 'warmMatte',
    light: 'threePt',
    lightAngle: 0,
    x: 0,
    y: 0,
    z: 0,
    perspective: null,
  };
  const shape: SlideShapeFormat = {
    id: 4,
    box: { x: 72, y: 72, w: 144, h: 72, rot: 0 },
    fill: { kind: 'solid', color: orange },
    line: {
      fill: { kind: 'none' },
      width: 1,
      compound: 'sng',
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
    threeD: THREE_D,
    textEffects: [],
    textThreeD: THREE_D,
    textRotation3d: null,
    table: false,
    fillable: true,
    lineable: true,
    lockAspect: false,
    descr: '',
    decorative: false,
    flip: [false, false],
  };
  const palette: SlidePaintPalette = {
    theme: [{ colors: [{ rgb: '4472C4', scheme: 'accent1', transparency: 0 }] }],
    patterns: [{ preset: 'pct5', tile: [128, 0, 0, 0, 8, 0, 0, 0] }],
  };
  const one = answer({ selection: [{ id: 4 }] as SlideEditResult['selection'] });
  const pane = (
    f: SlideShapeFormat = shape,
    pick: string | null = null,
    more: Partial<SlideEditResult> = {},
  ) => {
    const run = vi.fn();
    show(
      <FormatShapePane
        edit={one}
        query={() => Promise.resolve(answer({ shapeFormat: f, paintPalette: palette, ...more }))}
        run={run}
        pickPicture={() => Promise.resolve(pick)}
        clipboardPicture={() => Promise.resolve('Q0xJUA==')}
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

  it('sets the 3-D format and takes it away', async () => {
    const run = pane();
    fireEvent.click(await screen.findByTestId('format-page-effects'));
    fireEvent.click(screen.getByTestId('format-section-format3d'));
    const depth = screen.getByTestId<HTMLInputElement>('format-depth-size');
    fireEvent.change(depth, { target: { value: '12' } });
    fireEvent.blur(depth);
    expect(run).toHaveBeenLastCalledWith({ cmd: 'setThreeD', to: { depth: { size: 12 } } });
    fireEvent.change(screen.getByTestId('format-material'), { target: { value: 'metal' } });
    expect(run).toHaveBeenLastCalledWith({ cmd: 'setThreeD', to: { material: 'metal' } });
    fireEvent.click(screen.getByTestId('format-3d-reset'));
    expect(run).toHaveBeenLastCalledWith({ cmd: 'resetThreeD' });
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

  it('fills with a texture and with the picture on the clipboard', async () => {
    const textures = [
      { id: 'paper', png: 'QQ==' },
      { id: 'oak', png: 'Qg==' },
    ];
    const run = pane(shape, null, { textures });
    fireEvent.click(await screen.findByTestId('format-fill-picture'));
    await waitFor(() =>
      expect(run.mock.lastCall?.[0]).toMatchObject({
        fill: { kind: 'picture', data: 'QQ==', tile: { sx: 100, algn: 'tl' } },
      }),
    );
    cleanup();
    const fill = {
      kind: 'picture' as const,
      offsets: [0, 0, 0, 0] as [number, number, number, number],
      transparency: 20,
      rotate: true,
    };
    const next = pane({ ...shape, fill }, null, { textures });
    fireEvent.click(await screen.findByTestId('format-fill-texture'));
    fireEvent.click(await screen.findByRole('button', { name: 'Oak' }));
    expect(next.mock.lastCall?.[0]).toMatchObject({
      fill: { data: 'Qg==', transparency: 20, tile: { flip: 'none' } },
    });
    fireEvent.click(screen.getByTestId('format-fill-clipboard'));
    await waitFor(() =>
      expect(next.mock.lastCall?.[0]).toEqual({
        cmd: 'setShapeFill',
        fill: { ...fill, data: 'Q0xJUA==' },
      }),
    );
  });

  it('draws compound and gradient outlines and an inner shadow', async () => {
    const line = { ...shape.line, fill: { kind: 'solid' as const, color: orange } };
    const run = pane({ ...shape, line });
    fireEvent.click(await screen.findByTestId('format-section-line'));
    fireEvent.click(screen.getByTestId('format-line-compound'));
    fireEvent.click(await screen.findByRole('button', { name: 'Thick and thin' }));
    expect(run).toHaveBeenLastCalledWith({
      cmd: 'setShapeLine',
      line: { compound: 'thickThin' },
    });
    fireEvent.click(screen.getByTestId('format-line-gradient'));
    expect(run.mock.lastCall?.[0]).toMatchObject({ line: { fill: { kind: 'gradient' } } });
    fireEvent.click(screen.getByTestId('format-page-effects'));
    if (!screen.queryByTestId('format-shadow-presets'))
      fireEvent.click(screen.getByTestId('format-section-shadow'));
    fireEvent.click(screen.getByTestId('format-shadow-presets'));
    fireEvent.click(await screen.findByRole('button', { name: 'Inside, towards 45°' }));
    expect(run.mock.lastCall?.[0]).toMatchObject({
      cmd: 'setShapeEffect',
      effect: { kind: 'shadow', inner: true, angle: 45 },
    });
  });

  it('keeps the proportions and scales from the original size', async () => {
    const run = pane({ ...shape, lockAspect: true, original: [288, 144] });
    fireEvent.click(await screen.findByTestId('format-page-size'));
    const scale = screen.getByTestId<HTMLInputElement>('format-scale-w');
    expect(scale.value).toBe('50');
    fireEvent.change(scale, { target: { value: '100' } });
    fireEvent.blur(scale);
    expect(run).toHaveBeenLastCalledWith({
      cmd: 'setShapeBox',
      box: { ...shape.box, w: 288, h: 144 },
    });
    fireEvent.click(screen.getByTestId('format-lock-aspect'));
    expect(run).toHaveBeenLastCalledWith({ cmd: 'setLockAspect', on: false });
    fireEvent.click(screen.getByTestId('format-reset-size'));
    expect(run).toHaveBeenLastCalledWith({
      cmd: 'setShapeBox',
      box: { ...shape.box, w: 288, h: 144 },
    });
  });

  it('changes the colours of a picture and what its crop shows', async () => {
    const picture = {
      fx: { bright: 20_000 },
      crop: [25_000, 0, 25_000, 0],
    } as unknown as SlideEditResult['picture'];
    const run = pane({ ...shape, original: [144, 72] }, null, { picture });
    fireEvent.click(await screen.findByTestId('format-page-picture'));
    const contrast = await screen.findByTestId('format-picture-contrast');
    fireEvent.change(contrast, { target: { value: '-30' } });
    fireEvent.blur(contrast);
    expect(run).toHaveBeenLastCalledWith({
      cmd: 'pictureFx',
      fx: { bright: 20_000, contrast: -30_000 },
    });
    fireEvent.click(screen.getByTestId('format-section-crop'));
    const width = screen.getByTestId<HTMLInputElement>('format-crop-picture-w');
    expect(width.value).toBe('4');
    fireEvent.change(width, { target: { value: '2' } });
    fireEvent.blur(width);
    expect(run).toHaveBeenLastCalledWith({
      cmd: 'pictureCrop',
      crop: [0, 0, 0, 0],
      keepFrame: true,
    });
    const crop: [number, number, number, number] = [0.1, 0.2, 0.3, 0.05];
    cropOf(shape.box, placeOf(shape.box, crop)).forEach((v, i) => expect(v).toBeCloseTo(crop[i]!));
  });

  it('formats the background of one slide or of all', async () => {
    const run = vi.fn();
    const fill = { kind: 'solid' as const, color: orange };
    const query = () =>
      Promise.resolve(answer({ backgroundFormat: { fill, own: true }, paintPalette: palette }));
    const onHide = vi.fn();
    show(
      <BackgroundPane
        edit={one}
        slide={0}
        sources={{ query, file: () => Promise.resolve(null) }}
        run={run}
        hidden={false}
        onHide={onHide}
        onReset={() => undefined}
      />,
    );
    fireEvent.click(await screen.findByTestId('format-background-all'));
    expect(run).toHaveBeenLastCalledWith({ cmd: 'setBackgroundPaint', fill, all: true });
    expect(screen.queryByTestId('format-background-fill-none')).toBeNull();
    fireEvent.click(screen.getByTestId('format-background-fill-pattern'));
    expect(run.mock.lastCall?.[0]).toMatchObject({
      cmd: 'setBackgroundPaint',
      fill: { kind: 'pattern', fg: orange },
    });
    fireEvent.click(screen.getByTestId('format-background-hide'));
    expect(onHide).toHaveBeenCalled();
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
