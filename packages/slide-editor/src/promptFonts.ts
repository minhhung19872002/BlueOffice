import type { FontSource, SlidePromptLook } from '@blueoffice/platform';
import { useEffect } from 'react';

/** The bundled family that stands in for `font`, as the engine picks it. */
export function bundledFamily(font: string): string | null {
  const n = font.toLowerCase();
  if (/calibri|carlito/.test(n)) return 'Carlito';
  if (/cambria|caladea/.test(n)) return 'Caladea';
  if (/courier|consolas|mono/.test(n)) return 'LiberationMono';
  if (/times|tinos|georgia|garamond/.test(n)) return 'Tinos';
  if (/arial|helvetica|liberation ?sans/.test(n)) return 'LiberationSans';
  return null;
}

/** CSS family list of a prompt: the font itself where it is installed, else the bundled one. */
export function promptFamily(font: string | null | undefined): string {
  const own = font ? `"${font}", ` : '';
  return `${own}"BlueSlide ${bundledFamily(font ?? '') ?? 'Carlito'}", Carlito, sans-serif`;
}

const FACES = [
  ['Regular', 'normal', 'normal'],
  ['Bold', 'bold', 'normal'],
  ['Italic', 'normal', 'italic'],
  ['BoldItalic', 'bold', 'italic'],
] as const;

const asked = new Set<string>();

function load(fonts: FontSource, family: string): void {
  if (asked.has(family)) return;
  asked.add(family);
  for (const [suffix, weight, style] of FACES) {
    void fonts
      .load(`${family}-${suffix}.ttf`)
      .then((bytes) => {
        const face = new FontFace(`BlueSlide ${family}`, bytes as BufferSource, { weight, style });
        document.fonts.add(face);
        return face.load();
      })
      // Without the face the prompt stays in the next font of its list.
      .catch(() => asked.delete(family));
  }
}

/** Registers the bundled faces the prompts of the slide are written in (once each). */
export function usePromptFonts(
  fonts: FontSource | undefined,
  looks: readonly SlidePromptLook[] | undefined,
): void {
  const families = [...new Set((looks ?? []).map((l) => bundledFamily(l.font ?? '') ?? 'Carlito'))]
    .sort()
    .join('|');
  useEffect(() => {
    if (!fonts || !families || typeof FontFace === 'undefined') return;
    for (const f of families.split('|')) load(fonts, f);
  }, [fonts, families]);
}
