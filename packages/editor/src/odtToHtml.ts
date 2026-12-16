import { unzipEntries } from '@blueoffice/platform';

/**
 * Insert › Text from File for an .odt: the body of the package as HTML for the paste path
 * (headings, paragraphs, bold / italic / underline from automatic styles, line breaks,
 * tabs, spaces, list items, table rows). OpenDocument 1.3 Part 3: §5.1.1 office:text,
 * §5.1.2 text:h, §5.1.3 text:p, §6.1.7 text:span, §6.1.2–6.1.4 s / tab / line-break,
 * §5.3 text:list, §9.1 table:table, §16.27.28 style:text-properties.
 */

const TEXT = 'urn:oasis:names:tc:opendocument:xmlns:text:1.0';
const STYLE = 'urn:oasis:names:tc:opendocument:xmlns:style:1.0';
const FO = 'urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0';

const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

/** Local name of an element of the `prefix` vocabulary (namespace or prefix match). */
function odfName(el: Element, ns: string, prefix: string): string | null {
  const [p, local] = el.tagName.includes(':') ? el.tagName.split(':') : [null, el.tagName];
  if (el.namespaceURI === ns || p === prefix) return local ?? null;
  return null;
}

const textName = (el: Element) => odfName(el, TEXT, 'text');

function odfAttr(el: Element, ns: string, prefix: string, name: string): string | null {
  return el.getAttributeNS(ns, name) || el.getAttribute(`${prefix}:${name}`);
}

/** Character look of the automatic styles (§16.27.28): bold, italic, underline. */
interface Look {
  bold: boolean;
  italic: boolean;
  underline: boolean;
}

/** Automatic (and common) text styles by name. */
function textStyles(doc: Document): Map<string, Look> {
  const looks = new Map<string, Look>();
  for (const s of Array.from(doc.getElementsByTagName('*'))) {
    if (odfName(s, STYLE, 'style') !== 'style') continue;
    const name = odfAttr(s, STYLE, 'style', 'name');
    const props = Array.from(s.children).find(
      (c) => odfName(c, STYLE, 'style') === 'text-properties',
    );
    if (!name || !props) continue;
    const weight = odfAttr(props, FO, 'fo', 'font-weight');
    const posture = odfAttr(props, FO, 'fo', 'font-style');
    const under = odfAttr(props, STYLE, 'style', 'text-underline-style');
    looks.set(name, {
      bold: weight === 'bold' || Number(weight) >= 600,
      italic: posture === 'italic' || posture === 'oblique',
      underline: !!under && under !== 'none',
    });
  }
  return looks;
}

function inlineHtml(el: Element, looks: Map<string, Look>): string {
  let out = '';
  for (const n of Array.from(el.childNodes)) {
    if (n.nodeType === 3) {
      // Runs of white space collapse to one (§6.1.2): text:s spells the rest out.
      out += esc((n.textContent ?? '').replace(/\s+/g, ' '));
      continue;
    }
    if (n.nodeType !== 1) continue;
    const c = n as Element;
    const name = textName(c);
    if (name === 's') {
      const count = Number(odfAttr(c, TEXT, 'text', 'c') ?? '1') || 1;
      out += ' '.repeat(Math.min(count, 256));
    } else if (name === 'tab') out += '\t';
    else if (name === 'line-break') out += '<br>';
    else if (name === 'span' || name === 'a') {
      let inner = inlineHtml(c, looks);
      const look = looks.get(odfAttr(c, TEXT, 'text', 'style-name') ?? '');
      if (look?.underline) inner = `<u>${inner}</u>`;
      if (look?.italic) inner = `<i>${inner}</i>`;
      if (look?.bold) inner = `<b>${inner}</b>`;
      out += inner;
    } else if (name !== 'note' && name !== 'annotation' && name !== 'bookmark') {
      // Fields and other inline wrappers: their text.
      out += inlineHtml(c, looks);
    }
  }
  return out;
}

function blocksHtml(el: Element, looks: Map<string, Look>): string {
  let out = '';
  for (const c of Array.from(el.children)) {
    const name = textName(c);
    if (name === 'h') {
      const level = Math.min(
        Math.max(Number(odfAttr(c, TEXT, 'text', 'outline-level')) || 1, 1),
        6,
      );
      out += `<h${level}>${inlineHtml(c, looks)}</h${level}>`;
    } else if (name === 'p') {
      out += `<p>${inlineHtml(c, looks)}</p>`;
    } else if (name === 'list') {
      out += '<ul>';
      for (const item of Array.from(c.children)) {
        if (textName(item) !== 'list-item' && textName(item) !== 'list-header') continue;
        out += `<li>${blocksHtml(item, looks)}</li>`;
      }
      out += '</ul>';
    } else if (name === 'section' || name === 'index-body') {
      out += blocksHtml(c, looks);
    } else if (odfName(c, 'urn:oasis:names:tc:opendocument:xmlns:table:1.0', 'table') === 'table') {
      out += '<table>';
      for (const row of Array.from(c.getElementsByTagName('*'))) {
        if (
          odfName(row, 'urn:oasis:names:tc:opendocument:xmlns:table:1.0', 'table') !== 'table-row'
        )
          continue;
        out += '<tr>';
        for (const cell of Array.from(row.children)) {
          const cellName = odfName(
            cell,
            'urn:oasis:names:tc:opendocument:xmlns:table:1.0',
            'table',
          );
          if (cellName !== 'table-cell') continue;
          // A cell's paragraphs on one line (the paste path keeps one paragraph per row).
          const paras = Array.from(cell.children).filter((p) => textName(p) === 'p');
          out += `<td>${paras.map((p) => inlineHtml(p, looks)).join(' ')}</td>`;
        }
        out += '</tr>';
      }
      out += '</table>';
    }
  }
  return out;
}

/** The text body of `content.xml` as HTML. */
export function contentXmlToHtml(xml: string): string {
  const doc = new DOMParser().parseFromString(xml, 'application/xml');
  const looks = textStyles(doc);
  const body = Array.from(doc.getElementsByTagName('*')).find(
    (e) =>
      (e.namespaceURI === 'urn:oasis:names:tc:opendocument:xmlns:office:1.0' ||
        e.tagName.startsWith('office:')) &&
      e.tagName.endsWith('text') &&
      e.parentElement?.tagName.endsWith('body'),
  );
  return body ? blocksHtml(body, looks) : '';
}

/** The body of an .odt package as HTML, or null when it has no content part. */
export async function odtToHtml(bytes: Uint8Array): Promise<string | null> {
  const parts = await unzipEntries(bytes, ['content.xml']);
  const xml = parts.get('content.xml');
  return xml ? contentXmlToHtml(new TextDecoder().decode(xml)) : null;
}
