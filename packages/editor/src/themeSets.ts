import type { HeadLook } from '@blueoffice/platform';

/** Own theme colours, theme fonts and style sets of the Design tab, kept on this device. */
export interface ColorSet {
  name: string;
  /** dk1 lt1 dk2 lt2 accent1–6 hlink folHlink, `RRGGBB` (§20.1.6.2 clrScheme). */
  colors: string[];
}
export interface FontSet {
  name: string;
  major: string;
  minor: string;
}
/** Looks of Title, Heading 1 and Heading 2. */
export interface StyleSet {
  name: string;
  heads: HeadLook[];
}
export interface ThemeSets {
  colors: ColorSet[];
  fonts: FontSet[];
  styles: StyleSet[];
}

const KEY = 'bluedoc.design.sets';
const HEX = /^[0-9A-F]{6}$/i;
const text = (v: unknown): v is string => typeof v === 'string' && v.length > 0 && v.length < 64;

const look = (h: HeadLook) =>
  Number.isInteger(h?.size) &&
  Number.isInteger(h.spacing) &&
  typeof h.bold === 'boolean' &&
  typeof h.caps === 'boolean';

export function loadThemeSets(): ThemeSets {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? 'null') as Partial<ThemeSets> | null;
    return {
      colors: (Array.isArray(v?.colors) ? v.colors : []).filter(
        (s) => text(s.name) && s.colors?.length === 12 && s.colors.every((c) => HEX.test(c)),
      ),
      fonts: (Array.isArray(v?.fonts) ? v.fonts : []).filter(
        (s) => text(s.name) && text(s.major) && text(s.minor),
      ),
      styles: (Array.isArray(v?.styles) ? v.styles : []).filter(
        (s) => text(s.name) && s.heads?.length === 3 && s.heads.every(look),
      ),
    };
  } catch {
    return { colors: [], fonts: [], styles: [] };
  }
}

function save(sets: ThemeSets): ThemeSets {
  try {
    localStorage.setItem(KEY, JSON.stringify(sets));
  } catch {
    // Storage unavailable: nothing is kept.
  }
  return sets;
}

const put = <T extends { name: string }>(list: T[], s: T): T[] => [
  ...list.filter((o) => o.name !== s.name),
  s,
];

/** Keeps a set; one of the same name is replaced. */
export function saveColorSet(s: ColorSet): ThemeSets {
  const all = loadThemeSets();
  return save({ ...all, colors: put(all.colors, s) });
}

export function saveFontSet(s: FontSet): ThemeSets {
  const all = loadThemeSets();
  return save({ ...all, fonts: put(all.fonts, s) });
}

export function saveStyleSet(s: StyleSet): ThemeSets {
  const all = loadThemeSets();
  return save({ ...all, styles: put(all.styles, s) });
}

export function deleteThemeSet(part: keyof ThemeSets, name: string): ThemeSets {
  const all = loadThemeSets();
  const without = <T extends { name: string }>(list: T[]) => list.filter((s) => s.name !== name);
  return save({ ...all, [part]: without<{ name: string }>(all[part]) });
}

/** The first of "Custom 1", "Custom 2"… that is free. */
export function freeName(taken: string[], label: (n: number) => string): string {
  let n = 1;
  while (taken.includes(label(n))) n++;
  return label(n);
}
