/** The system clipboard of web and desktop. */
import type { ClipboardAccess, ClipboardContent, ClipboardItems, ClipboardOwn } from './types';

/** Media types of the apps' own clipboard formats. */
export const CLIP_MIME = {
  /** Content of BlueDoc (`bo_edit::INTERNAL_MIME`). */
  doc: 'application/x-blueoffice-blocks+json',
  /** Cells of BlueSheet. */
  sheet: 'application/x-blueoffice-cells+json',
} as const;

const OWN: readonly string[] = Object.values(CLIP_MIME);

/** The content of format `mime` in what was read. */
export function ownForm(c: ClipboardContent, mime: string): string | undefined {
  return c.own?.find((o) => o.mime === mime)?.data;
}

/**
 * Formats of a page go under this prefix (W3C Clipboard API, "web custom formats"): other
 * programs do not see them, unlike data hidden in the HTML.
 */
const WEB = 'web ';

function takes(type: string): boolean {
  return typeof ClipboardItem.supports === 'function' && ClipboardItem.supports(type);
}

type ReadAll = (options?: { unsanitized: string[] }) => Promise<ClipboardItem[]>;

/** Async Clipboard API (works in browsers and in the Tauri WebView). */
export class BrowserClipboard implements ClipboardAccess {
  readText(): Promise<string> {
    return navigator.clipboard.readText();
  }
  writeText(text: string): Promise<void> {
    return navigator.clipboard.writeText(text);
  }
  async readHtml(): Promise<string> {
    if (!navigator.clipboard.read) return '';
    for (const item of await navigator.clipboard.read()) {
      if (item.types.includes('text/html')) return (await item.getType('text/html')).text();
    }
    return '';
  }
  writeHtml(html: string, text: string): Promise<void> {
    if (typeof ClipboardItem === 'undefined') return this.writeText(text);
    return this.put({ text, html });
  }
  async writeItems(items: ClipboardItems): Promise<void> {
    if (typeof ClipboardItem === 'undefined') return this.writeText(items.text);
    try {
      await this.put(items);
    } catch {
      // Some hosts refuse pictures or own formats: keep the text at least.
      await this.writeHtml(items.html ?? items.text, items.text);
    }
  }
  private put({ text, html, png, own }: ClipboardItems): Promise<void> {
    const data: Record<string, Blob> = {};
    const add = (type: string, part: BlobPart) => (data[type] = new Blob([part], { type }));
    if (html) add('text/html', html);
    if (png) add('image/png', png as BlobPart);
    for (const o of own ?? []) if (takes(WEB + o.mime)) add(WEB + o.mime, o.data);
    // A picture has no text: programs that ask for text first would paste nothing.
    if (text || !Object.keys(data).length) add('text/plain', text);
    return navigator.clipboard.write([new ClipboardItem(data)]);
  }
  async read(): Promise<ClipboardContent> {
    const out: ClipboardContent = {};
    const read = navigator.clipboard.read.bind(navigator.clipboard) as ReadAll;
    // The page as its program wrote it, with its styles; the importers never run or load
    // anything of it. Browsers without that option hand out their cleaned form.
    const items = await read({ unsanitized: ['text/html'] }).catch((e: unknown) => {
      if (e instanceof Error && e.name === 'NotAllowedError') throw e;
      return read();
    });
    const own: ClipboardOwn[] = [];
    for (const item of items) {
      for (const type of item.types) {
        const mime = type.startsWith(WEB) ? type.slice(WEB.length) : '';
        if (mime && !OWN.includes(mime)) continue;
        const blob = await item.getType(type);
        if (mime) own.push({ mime, data: await blob.text() });
        else if (type === 'image/png' && !out.image) {
          out.image = new Uint8Array(await blob.arrayBuffer());
        } else if (type === 'text/html' && out.html === undefined) out.html = await blob.text();
        else if (type === 'text/plain' && out.text === undefined) out.text = await blob.text();
      }
    }
    if (own.length) out.own = own;
    return out;
  }
}

type Call = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;

/** Answer of the shell's `clipboard_read` (bytes in base64). */
interface Found {
  text?: string;
  html?: string;
  rtf?: string;
  png?: string;
  xml?: string;
  document?: string;
  drawing?: string;
  slides?: string;
  own?: ClipboardOwn[];
}

function toBase64(bytes: Uint8Array): string {
  let bin = '';
  for (let i = 0; i < bytes.length; i += 0x8000) {
    bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  }
  return btoa(bin);
}

const fromBase64 = (b64: string): Uint8Array => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));

/**
 * The clipboard of the desktop apps, through the shell (`clip_cmds.rs`): every form a program
 * offers, and the apps' own forms as the web version reads them. Where the shell has none
 * (other systems than Windows) the web view's clipboard is used.
 */
export class DesktopClipboard extends BrowserClipboard {
  readonly direct = true;

  constructor(private readonly call: Call) {
    super();
  }

  override async writeHtml(html: string, text: string): Promise<void> {
    await this.writeItems({ html, text });
  }

  override async writeItems(items: ClipboardItems): Promise<void> {
    const { text, html, png, rtf, drawing, slides, own } = items;
    try {
      await this.call('clipboard_write', {
        content: {
          text,
          html,
          png: png && toBase64(png),
          rtf: rtf && toBase64(rtf),
          drawing: drawing && toBase64(drawing),
          slides: slides && toBase64(slides),
          own: own ?? [],
        },
      });
    } catch {
      if (typeof ClipboardItem === 'undefined') await this.writeText(text);
      else await super.writeItems(items);
    }
  }

  /**
   * Through the shell like the other forms: the web view may ask for a permission first, or
   * refuse while its window is not in front, and Paste would do nothing.
   */
  override async readText(): Promise<string> {
    let f: Found;
    try {
      f = await this.call<Found>('clipboard_read', { own: [] });
    } catch {
      return super.readText();
    }
    return f.text ?? '';
  }

  override async readHtml(): Promise<string> {
    return (await this.read()).html ?? '';
  }

  override async read(): Promise<ClipboardContent> {
    let f: Found;
    try {
      f = await this.call<Found>('clipboard_read', { own: OWN });
    } catch {
      return super.read();
    }
    const out: ClipboardContent = {};
    if (f.text) out.text = f.text;
    if (f.html) out.html = f.html;
    if (f.png) out.image = fromBase64(f.png);
    if (f.rtf) out.rtf = fromBase64(f.rtf);
    if (f.xml) out.xml = fromBase64(f.xml);
    if (f.document) out.document = fromBase64(f.document);
    if (f.drawing) out.drawing = fromBase64(f.drawing);
    if (f.slides) out.slides = fromBase64(f.slides);
    if (f.own?.length) out.own = f.own;
    return out;
  }
}
