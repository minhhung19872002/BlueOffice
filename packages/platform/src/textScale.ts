/**
 * The text size of the system (Windows: Settings › Accessibility › Text size, 100–225 %).
 *
 * The web view of the desktop apps grows with it as a whole: a CSS pixel becomes larger. That is
 * right for the ribbon, menus and dialogs, but not for documents: at 100 % zoom a page of 21 cm
 * keeps its size on screen, as in other word processors, whatever the text size is. Documents
 * therefore divide by this number when they turn points into CSS pixels (`pxPerPt` of
 * `@blueoffice/canvas-host`); zoom levels, shown or saved, stay as they are.
 *
 * 1 in a browser, which does not follow the setting; the desktop shell sets it before the first
 * render. A page can also be given one as `<html data-text-scale="1.1">`.
 */

const MIN = 1;
const MAX = 2.25;

const clamp = (v: number) => (Number.isFinite(v) ? Math.min(MAX, Math.max(MIN, v)) : 1);

const ofPage = () =>
  typeof document === 'undefined'
    ? 1
    : clamp(Number(document.documentElement.dataset.textScale || 1));

let current: number | undefined;
const listeners = new Set<() => void>();

/** How much larger than the display scale a CSS pixel is. */
export function textScale(): number {
  current ??= ofPage();
  return current;
}

export function setTextScale(value: number): void {
  const next = clamp(value);
  if (next === textScale()) return;
  current = next;
  for (const l of [...listeners]) l();
}

/** Calls `listener` after each change; returns the function that stops it. */
export function onTextScaleChange(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}
