// @vitest-environment happy-dom
import type { SlidePaintPalette } from '@blueoffice/platform';
import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { RecolorGallery, recolorsOf } from '../src/pictureRecolor';

afterEach(cleanup);

const t = (key: string, o?: Record<string, unknown>) => (o ? `${key}(${String(o.name)})` : key);
const SCHEMES = ['bg1', 'tx1', 'bg2', 'tx2', ...[1, 2, 3, 4, 5, 6].map((n) => `accent${n}`)];
const palette: SlidePaintPalette = {
  theme: SCHEMES.map((scheme) => ({ colors: [{ rgb: '4472C4', scheme, transparency: 0 }] })),
  patterns: [],
};

describe('recolour rows of a theme', () => {
  it('are seven plain ones, seven dark and seven light', () => {
    const list = recolorsOf(palette, t)!;
    expect(list).toHaveLength(21);
    expect(list.slice(0, 7).map((p) => p.id.split('.')[1])).toEqual([
      'none',
      'grayscale',
      'sepia',
      'washout',
      'bw25',
      'bw50',
      'bw75',
    ]);
    expect(list[7]!.id).toBe('recolor.dark.tx2');
    expect(list[14]!.id).toBe('recolor.light.bg2');
    // From black, and to white.
    expect(list[8]!.fx.duotone![0]).toBe(0);
    expect(list[15]!.fx.duotone![1]).toBe(0xffffff);
    // The hue of the colour stays: most blue, least red.
    for (const c of [list[8]!.fx.duotone![1], list[15]!.fx.duotone![0]]) {
      const [r, g, b] = [c >> 16, (c >> 8) & 255, c & 255];
      expect(r < g && g < b).toBe(true);
    }
  });

  it('are left to the gallery when the theme lacks a colour', async () => {
    const few = { ...palette, theme: palette.theme.slice(0, 5) };
    expect(recolorsOf(few, t)).toBeNull();
    render(
      <RecolorGallery
        t={t}
        load={() => Promise.resolve(few)}
        gallery={(r) => <p data-testid="g">{String(r)}</p>}
      />,
    );
    expect((await screen.findByTestId('g')).textContent).toBe('undefined');
  });
});
