/**
 * The mark of a copy in its HTML: it tells a window that what the clipboard holds is its own
 * last copy, of which it has the lossless form. It says nothing about the document.
 */
const MARK = 'data-bo-clip';

/** `html` with a new mark on its outermost element. */
export function withClipMark(html: string): string {
  const id = Array.from({ length: 4 }, () => Math.random().toString(36).slice(2, 8)).join('');
  return html.replace(/<(div|span)\b/, `<$1 ${MARK}="${id}"`);
}

/** The mark in `html`, '' without one. */
export function clipMark(html: string): string {
  return new RegExp(`<(?:div|span) [^>]*${MARK}="([a-z0-9]+)"`).exec(html)?.[1] ?? '';
}
