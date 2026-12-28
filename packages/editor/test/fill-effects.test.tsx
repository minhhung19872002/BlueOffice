// @vitest-environment happy-dom
import { createI18n, I18nextProvider } from '@blueoffice/i18n';
import type { EditCommand, EditResult, PageFill } from '@blueoffice/platform';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { FillEffectsDialog } from '../src/FillEffectsDialog';
import {
  gradientFill,
  gradientOf,
  patternBmp,
  shadingOf,
  SHADING_STYLES,
  texturePng,
  TEXTURES,
  variantsOf,
  type GradientChoice,
} from '../src/pageFill';

afterEach(cleanup);
const i18n = createI18n('en-US');
const choice: GradientChoice = {
  colors: 'two',
  color1: 'FF0000',
  color2: '0000FF',
  light: 100,
  preset: 0,
  style: 'vertical',
  variant: 2,
};

function show(design: { pageColor?: string; pageFill?: PageFill } = {}) {
  const run = vi.fn((_: EditCommand) => Promise.resolve(null));
  const query = (cmd: EditCommand) =>
    Promise.resolve(
      (cmd.cmd === 'patternFills'
        ? {
            patternFills: {
              patterns: [{ preset: 'pct50', tile: [170, 85, 170, 85, 170, 85, 170, 85] }],
              fill: null,
            },
          }
        : { design }) as unknown as EditResult,
    );
  const file = { name: 'sea.png', base64: 'iVBORw0=' };
  render(
    <I18nextProvider i18n={i18n}>
      <FillEffectsDialog
        run={run}
        query={query}
        onClose={() => {}}
        pickPicture={() => Promise.resolve(file)}
      />
    </I18nextProvider>,
  );
  return run;
}
const press = (id: string) => fireEvent.click(screen.getByTestId(id));

describe('fill effects of the page', () => {
  it('writes a gradient as the attributes of the page background and reads it again', () => {
    expect(gradientFill(choice)).toEqual({
      cmd: 'setPageFill',
      color: 'FF0000',
      fill: {
        kind: 'gradient',
        angle: -90,
        focus: 50,
        focusPosition: [0, 0],
        color2: { r: 0, g: 0, b: 255 },
      },
    });
    for (const style of SHADING_STYLES)
      for (let variant = 0; variant < variantsOf(style); variant++) {
        const g = { ...choice, style, variant };
        expect(gradientOf(gradientFill(g).fill, 'FF0000')).toEqual(g);
      }
    const dark = gradientFill({ ...choice, colors: 'one', light: 25 });
    expect(dark.fill?.color2Expr).toBe('fill darken(128)');
    expect(dark.fill?.color2).toEqual({ r: 128, g: 0, b: 0 });
    expect(gradientOf(dark.fill, 'FF0000')).toMatchObject({ colors: 'one', light: 25 });
    expect(shadingOf('fromCorner', 3).at).toEqual([1000, 1000]);
  });

  it('draws the textures as real pictures and patterns as two-colour bitmaps', () => {
    for (const name of TEXTURES) {
      const png = Uint8Array.from(atob(texturePng(name)), (c) => c.charCodeAt(0));
      expect(String.fromCharCode(...png.subarray(1, 4))).toBe('PNG');
      const size = 64 * (64 * 3 + 1);
      // Signature, IHDR, then IDAT: 2 bytes of zlib and one stored block of all the pixels.
      expect(new DataView(png.buffer).getUint32(33)).toBe(2 + 5 + size + 4);
      const pixels = png.subarray(48, 48 + size);
      expect(new Set(pixels).size, name).toBeGreaterThan(4);
    }
    const bmp = patternBmp([1, 2, 3, 4, 5, 6, 7, 8]);
    expect(bmp).toHaveLength(94);
    expect([bmp[62], bmp[90]]).toEqual([8, 1]);
  });

  it('sends what the tab in front shows', async () => {
    const run = show({ pageColor: 'C6E0B4' });
    await waitFor(() =>
      expect((screen.getByTestId('fill-color1') as HTMLInputElement).value).toBe('#c6e0b4'),
    );
    press('fill-effects-ok');
    expect(run).toHaveBeenLastCalledWith(
      gradientFill({
        ...choice,
        color1: 'C6E0B4',
        color2: 'FFFFFF',
        style: 'horizontal',
        variant: 0,
      }),
    );
    press('fill-effects-texture');
    expect((screen.getByTestId('fill-effects-ok') as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(document.querySelector('[data-fill="texture:linen"]')!);
    press('fill-effects-ok');
    expect(run).toHaveBeenLastCalledWith(
      expect.objectContaining({ fill: { kind: 'tile', title: 'linen' } }),
    );
    press('fill-effects-pattern');
    fireEvent.click(document.querySelector('[data-fill="pattern:pct50"]')!);
    press('fill-effects-ok');
    expect(run).toHaveBeenLastCalledWith(
      expect.objectContaining({
        color: '000000',
        fill: { kind: 'pattern', title: 'pct50', color2: { r: 255, g: 255, b: 255 } },
      }),
    );
    press('fill-effects-picture');
    press('fill-select-picture');
    await screen.findByText('sea.png');
    press('fill-effects-ok');
    expect(run).toHaveBeenLastCalledWith(
      expect.objectContaining({ fill: { kind: 'frame', title: 'sea.png', lockAspect: true } }),
    );
  });

  it('opens at the fill the page has', async () => {
    show({ pageColor: 'FF0000', pageFill: gradientFill(choice).fill! });
    await waitFor(() =>
      expect((screen.getByTestId('fill-style-vertical') as HTMLInputElement).checked).toBe(true),
    );
    expect(document.querySelector('[data-fill="variant:2"]')?.getAttribute('aria-pressed')).toBe(
      'true',
    );
  });
});
