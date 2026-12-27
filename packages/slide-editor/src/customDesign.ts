/**
 * Colour sets, font sets and themes of one's own (Design tab). They are kept on this device for
 * every deck; a colour set used in a deck is in its file as well.
 */
import type { SlideDeckTheme, SlideNamedColors } from '@blueoffice/platform';

export interface NamedFonts {
  name: string;
  fonts: [string, string];
}

/** A saved theme: its file and what the gallery shows of it. */
export interface SavedTheme {
  name: string;
  /** `.thmx`, base64. */
  file: string;
  look: Omit<SlideDeckTheme, 'master' | 'name'>;
}

export interface CustomDesign {
  colors: SlideNamedColors[];
  fonts: NamedFonts[];
  themes: SavedTheme[];
}

const KEY = 'bo.slide.customDesign';
const EMPTY: CustomDesign = { colors: [], fonts: [], themes: [] };
/** Themes kept, and the size of the largest one (base64): pictures fill the storage quickly. */
const MAX_THEMES = 12;
const MAX_THEME = 400_000;

const listeners = new Set<() => void>();
let now: CustomDesign | null = null;

function read(): CustomDesign {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? 'null') as Partial<CustomDesign> | null;
    const list = <T>(x: T[] | undefined): T[] => (Array.isArray(x) ? x : []);
    return { colors: list(v?.colors), fonts: list(v?.fonts), themes: list(v?.themes) };
  } catch {
    return EMPTY;
  }
}

export function customDesign(): CustomDesign {
  return (now ??= read());
}

/** `false`: the device has no room for it (it is there until the window closes). */
function write(next: CustomDesign): boolean {
  now = next;
  let kept = true;
  try {
    localStorage.setItem(KEY, JSON.stringify(next));
  } catch {
    kept = false;
  }
  listeners.forEach((f) => f());
  return kept;
}

export function onCustomDesign(f: () => void): () => void {
  listeners.add(f);
  return () => listeners.delete(f);
}

/** `list` with `x`, in the place of an earlier one of that name (or of `old`). */
function put<T extends { name: string }>(list: T[], x: T, old?: string): T[] {
  const rest = list.filter((y) => y.name !== x.name || y.name === old);
  const at = rest.findIndex((y) => y.name === (old ?? x.name));
  return at < 0 ? [...rest, x] : rest.map((y, i) => (i === at ? x : y));
}

export const keepColors = (x: SlideNamedColors, old?: string) =>
  write({ ...customDesign(), colors: put(customDesign().colors, x, old) });
export const keepFonts = (x: NamedFonts, old?: string) =>
  write({ ...customDesign(), fonts: put(customDesign().fonts, x, old) });

/** Keeps a saved theme for the gallery; one with large pictures stays a file only. */
export function keepTheme(x: SavedTheme): boolean {
  if (x.file.length > MAX_THEME) return false;
  return write({
    ...customDesign(),
    themes: put(customDesign().themes, x).slice(-MAX_THEMES),
  });
}

export function forget(kind: keyof CustomDesign, name: string): void {
  const all = customDesign();
  write({ ...all, [kind]: (all[kind] as { name: string }[]).filter((x) => x.name !== name) });
}

/** The sets of this device and those that came with the deck. */
export function allColors(deck: SlideNamedColors[] | undefined, own: SlideNamedColors[]) {
  return [...own, ...(deck ?? []).filter((d) => own.every((o) => o.name !== d.name))];
}

/** "Custom 1", "Custom 2", …: the first one free. */
export function freeName(taken: { name: string }[], make: (n: number) => string): string {
  let n = 1;
  while (taken.some((x) => x.name === make(n))) n += 1;
  return make(n);
}

/** Forgets what was read (tests). */
export function reloadCustomDesign(): void {
  now = null;
}
