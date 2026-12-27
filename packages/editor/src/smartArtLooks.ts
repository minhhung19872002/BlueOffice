import type { SlideSmartArtColors, SlideSmartArtStyle } from '@blueoffice/platform';

type T = (key: string, o?: Record<string, unknown>) => string;

/** Choices of a gallery under one heading. */
export interface SmartArtChoices<Id extends string> {
  /** i18n key below `slideEditor.smartart.looks`. */
  title: string;
  /** Number in the heading (accent colours). */
  n?: number;
  ids: Id[];
}

const ACCENTS = [1, 2, 3, 4, 5, 6] as const;

/**
 * The colourings of the gallery: first those of the theme (`bo_pptx::diagram_layout::looks`), then
 * BlueOffice's own palettes.
 */
export const SMARTART_COLOR_GROUPS: SmartArtChoices<SlideSmartArtColors>[] = [
  { title: 'dark', ids: ['dark1Lines', 'dark2Lines', 'dark2'] },
  { title: 'accents', ids: ['accents', 'accents23', 'accents34', 'accents45', 'accents56'] },
  ...ACCENTS.map((n): SmartArtChoices<SlideSmartArtColors> => ({
    title: 'accent',
    n,
    ids: [`accent${n}Lines`, `accent${n}`, `accent${n}Range`, `accent${n}Cycle`, `accent${n}Clear`],
  })),
  { title: 'own', ids: ['colorful', 'blue', 'green', 'orange', 'purple', 'gray'] },
];

/** The looks of the gallery (`bo_pptx::diagram_layout::Fill`). */
export const SMARTART_STYLE_GROUPS: SmartArtChoices<SlideSmartArtStyle>[] = [
  { title: 'flat', ids: ['fill', 'outline', 'flat', 'soft', 'gradient', 'deep'] },
  {
    title: 'solid',
    ids: ['bevel', 'sunken', 'ridge', 'matte', 'block', 'slab', 'metal', 'well', 'tilt'],
  },
];

export const SMARTART_STYLES = SMARTART_STYLE_GROUPS.flatMap((g) => g.ids);

/** The name of a colouring. */
export function smartArtColorName(t: T, c: SlideSmartArtColors): string {
  const k = 'slideEditor.smartart.palette';
  const accent = /^accent(\d)(\w*)$/.exec(c);
  if (accent) return t(`${k}.accent${accent[2] || 'Plain'}`, { n: accent[1] });
  const pair = /^accents(\d)(\d)$/.exec(c);
  if (pair) return t(`${k}.accentsBetween`, { a: pair[1], b: pair[2] });
  return t(`${k}.${c}`);
}

/** The heading of a group of choices. */
export const smartArtGroupName = (t: T, g: SmartArtChoices<string>): string =>
  t(`slideEditor.smartart.looks.${g.title}`, g.n ? { n: g.n } : undefined);

/** Does the colouring depend on the theme of the document? */
export const followsTheme = (c: SlideSmartArtColors): boolean => /^(accent|dark)/.test(c);
