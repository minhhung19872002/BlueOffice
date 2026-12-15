import { unzipEntries } from '@blueoffice/platform';

/**
 * Insert › Text from File for a .docx: the body of the package as HTML for the paste
 * path (paragraphs, headings, run formatting, line breaks, tabs, table rows).
 * WordprocessingML per ECMA-376 Part 1, §17.2 (body), §17.3.1 (paragraphs), §17.3.2 (runs),
 * §17.4 (tables).
 */

const W = 'http://schemas.openxmlformats.org/wordprocessingml/2006/main';

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

/** Local name of a WordprocessingML element, or null for other vocabularies. */
function wName(el: Element): string | null {
  const [prefix, local] = el.tagName.includes(':') ? el.tagName.split(':') : [null, el.tagName];
  if (el.namespaceURI === W || prefix === 'w') return local ?? null;
  return null;
}

/** WordprocessingML children of `el` named `name` (all of them when absent). */
function wChildren(el: Element, name?: string): Element[] {
  return Array.from(el.children).filter((c) => {
    const n = wName(c);
    return n !== null && (name === undefined || n === name);
  });
}

function child(el: Element, name: string): Element | null {
  return wChildren(el, name)[0] ?? null;
}

const attr = (el: Element | null | undefined, name: string) =>
  el ? (el.getAttributeNS(W, name) ?? el.getAttribute(`w:${name}`)) : null;

const val = (el: Element | null) => attr(el, 'val');

/** On / off property (§17.17.4 ST_OnOff): present and not false. */
const on = (el: Element | null) => !!el && !['0', 'false', 'off'].includes(val(el) ?? '');

/** Heading level of a paragraph style id (`Heading1`…`Heading6`, `Title` as 1). */
export function headingLevel(styleId: string | null): number | null {
  if (!styleId) return null;
  if (/^title$/i.test(styleId)) return 1;
  const m = /^heading\s?([1-6])$/i.exec(styleId);
  return m ? Number(m[1]) : null;
}

/** A run (§17.3.2.25 r) as HTML. */
function runHtml(r: Element): string {
  const rPr = child(r, 'rPr');
  let text = '';
  for (const c of wChildren(r)) {
    const n = wName(c);
    if (n === 't') text += esc(c.textContent ?? '');
    else if (n === 'tab') text += '\t';
    else if (n === 'br' || n === 'cr') text += '<br>';
    else if (n === 'noBreakHyphen') text += '\u2011';
  }
  if (!text || !rPr) return text;
  const css: string[] = [];
  const color = val(child(rPr, 'color'));
  if (color && /^[0-9a-f]{6}$/i.test(color)) css.push(`color:#${color}`);
  const sz = Number(val(child(rPr, 'sz')));
  if (sz > 0) css.push(`font-size:${sz / 2}pt`);
  const font = attr(child(rPr, 'rFonts'), 'ascii');
  if (font) css.push(`font-family:'${font.replace(/['<>&"]/g, '')}'`);
  if (css.length) text = `<span style="${css.join(';')}">${text}</span>`;
  const wrap = (tag: string) => (text = `<${tag}>${text}</${tag}>`);
  if (on(child(rPr, 'b'))) wrap('b');
  if (on(child(rPr, 'i'))) wrap('i');
  const u = val(child(rPr, 'u'));
  if (child(rPr, 'u') && u !== 'none') wrap('u');
  if (on(child(rPr, 'strike'))) wrap('s');
  const va = val(child(rPr, 'vertAlign'));
  if (va === 'superscript') wrap('sup');
  else if (va === 'subscript') wrap('sub');
  return text;
}

/** Run containers whose runs are part of the text (§17.16.22 hyperlink, §17.13.5.18 ins, …). */
const CONTAINERS = new Set(['hyperlink', 'ins', 'smartTag', 'sdt', 'sdtContent', 'fldSimple']);

/** Runs of a paragraph, hyperlinks and other run containers included (deleted text left out). */
function inlineHtml(el: Element): string {
  let out = '';
  for (const c of wChildren(el)) {
    const n = wName(c) ?? '';
    if (n === 'r') out += runHtml(c);
    else if (CONTAINERS.has(n)) out += inlineHtml(c);
  }
  return out;
}

const ALIGN: Record<string, string> = {
  center: 'center',
  right: 'right',
  end: 'right',
  both: 'justify',
  distribute: 'justify',
};

function paragraphHtml(p: Element): string {
  const pPr = child(p, 'pPr');
  const level = headingLevel(val(pPr && child(pPr, 'pStyle')));
  const align = ALIGN[val(pPr && child(pPr, 'jc')) ?? ''];
  const tag = level ? `h${level}` : 'p';
  const style = align ? ` style="text-align:${align}"` : '';
  return `<${tag}${style}>${inlineHtml(p)}</${tag}>`;
}

function blocksHtml(el: Element): string {
  let out = '';
  for (const c of wChildren(el)) {
    const n = wName(c);
    if (n === 'p') out += paragraphHtml(c);
    else if (n === 'tbl') {
      out += '<table>';
      for (const tr of wChildren(c, 'tr')) {
        out += '<tr>';
        for (const tc of wChildren(tr, 'tc')) {
          // A cell's paragraphs on one line (the paste path keeps one paragraph per row).
          out += `<td>${wChildren(tc, 'p').map(inlineHtml).join(' ')}</td>`;
        }
        out += '</tr>';
      }
      out += '</table>';
    } else if (n === 'sdt') {
      const content = child(c, 'sdtContent');
      if (content) out += blocksHtml(content);
    }
  }
  return out;
}

/** The body of `document.xml` as HTML. */
export function documentXmlToHtml(xml: string): string {
  const doc = new DOMParser().parseFromString(xml, 'application/xml');
  const root = doc.documentElement;
  const body = root ? child(root, 'body') : null;
  return body ? blocksHtml(body) : '';
}

/** The body of a .docx package as HTML, or null when it has no main document part. */
export async function docxToHtml(bytes: Uint8Array): Promise<string | null> {
  const parts = await unzipEntries(bytes, ['word/document.xml']);
  const xml = parts.get('word/document.xml');
  return xml ? documentXmlToHtml(new TextDecoder().decode(xml)) : null;
}
