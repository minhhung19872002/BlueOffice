/** The colour gallery of a picture with the colours of the slide's theme, and any other colour. */
import type { SlidePaintPalette } from '@blueoffice/platform';
import { lightRecolor, themeRecolors, type PicturePreset, type RecolorTint } from '@blueoffice/ui';
import { useEffect, useMemo, useState, type ReactNode } from 'react';
import { ShapeColorMenu, type PaletteLoader } from './format/ShapeColorMenu';

type T = (key: string, options?: Record<string, unknown>) => string;

const ACCENTS = [1, 2, 3, 4, 5, 6].map((n) => `accent${n}`);

/** The recolour rows of a theme; `null`: it lacks a colour. */
export function recolorsOf(palette: SlidePaintPalette, t: T): PicturePreset[] | null {
  const base = palette.theme.flatMap((c) => c.colors.slice(0, 1));
  const row = (schemes: string[], key: string): RecolorTint[] =>
    schemes.flatMap((id) => {
      const c = base.find((x) => x.scheme === id);
      return c
        ? [{ id, rgb: c.rgb, name: t(key, { name: t(`slideFormat.themeColor.${id}`) }) }]
        : [];
    });
  const dark = row(['tx2', ...ACCENTS], 'slideMenus.recolorDark');
  const light = row(['bg2', ...ACCENTS], 'slideMenus.recolorLight');
  return dark.length === 7 && light.length === 7 ? themeRecolors(dark, light) : null;
}

/** `gallery` once the colours of the theme are known (without them, as in a file without a theme). */
export function RecolorGallery({
  t,
  load,
  gallery,
}: {
  t: T;
  load: PaletteLoader;
  gallery: (recolors?: PicturePreset[]) => ReactNode;
}) {
  const [palette, setPalette] = useState<SlidePaintPalette | null | undefined>(undefined);
  useEffect(() => {
    let live = true;
    load().then(
      (p) => live && setPalette(p),
      () => live && setPalette(null),
    );
    return () => {
      live = false;
    };
  }, [load]);
  const recolors = useMemo(
    () => (palette ? (recolorsOf(palette, t) ?? undefined) : undefined),
    [palette, t],
  );
  return palette === undefined ? null : <>{gallery(recolors)}</>;
}

/** Any colour to white. */
export function RecolorMore({
  load,
  onPick,
}: {
  load: PaletteLoader;
  onPick: (duotone: [number, number]) => void;
}) {
  return <ShapeColorMenu load={load} onPick={(c) => c && onPick(lightRecolor(c.rgb))} />;
}
