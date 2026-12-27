/**
 * The mark of a copy in its HTML: it tells a window that what the clipboard holds is its own
 * last copy, of which it has the lossless form. It says nothing about the document.
 */
const MARK = 'data-bo-clip';

/** `html` with a new mark on its first element. Browsers drop comments, so not in one. */
export function withClipMark(html: string): string {
  const id = Array.from({ length: 4 }, () => Math.random().toString(36).slice(2, 8)).join('');
  let done = false;
  return html.replace(/<!--[\s\S]*?-->|<(?:div|span)\b/g, (found) => {
    if (done || found.startsWith('<!--')) return found;
    done = true;
    return `${found} ${MARK}="${id}"`;
  });
}

/** The mark in `html`, '' without one. */
export function clipMark(html: string): string {
  return new RegExp(`<(?:div|span) [^>]*${MARK}="([a-z0-9]+)"`).exec(html)?.[1] ?? '';
}
