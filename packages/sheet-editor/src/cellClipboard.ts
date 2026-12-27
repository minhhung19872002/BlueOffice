import {
  CLIP_MIME,
  ownForm,
  type ClipboardAccess,
  type ClipboardContent,
  type SheetClipData,
  type SheetHost,
} from '@blueoffice/platform';

/** Longest page or workbook looked at. */
const MAX_HTML = 32 << 20;

/**
 * Puts the copied cells on the system clipboard: their text, a table for other programs and the
 * cells themselves for other windows. False: other windows get less than was copied.
 */
export async function writeCells(
  host: SheetHost,
  clipboard: ClipboardAccess,
  text: string,
  name: string,
): Promise<boolean> {
  let more: SheetClipData | null = null;
  if (clipboard.writeItems) {
    try {
      more = await host.exec<SheetClipData | null>({ cmd: 'clipData', name });
    } catch {
      // The text still goes there.
    }
  }
  if (more?.html && clipboard.writeItems) {
    const own = more.data ? [{ mime: CLIP_MIME.sheet, data: more.data }] : [];
    await clipboard.writeItems({ text, html: more.html, own });
    return !more.left;
  }
  await clipboard.writeText(text);
  return !more?.left;
}

/**
 * Makes the cells or the table on the system clipboard the copied ones of this workbook; false:
 * there is only text.
 */
export async function takeCells(host: SheetHost, clipboard: ClipboardAccess): Promise<boolean> {
  if (!clipboard.read) return false;
  let content: ClipboardContent;
  try {
    content = await clipboard.read();
  } catch {
    return false; // not allowed, or nothing a page may read
  }
  const { html, xml } = content;
  const cells = ownForm(content, CLIP_MIME.sheet);
  const forms = [
    cells ? { data: cells } : null,
    // Another spreadsheet's values and formulas in full.
    xml && xml.length <= MAX_HTML ? { xml: new TextDecoder().decode(xml) } : null,
    html && html.length <= MAX_HTML && /<table[\s>]/i.test(html) ? { html } : null,
  ];
  for (const form of forms) {
    if (!form) continue;
    try {
      const { taken } = await host.exec<{ taken: boolean }>({ cmd: 'takeClip', ...form });
      if (taken) return true;
    } catch {
      // Damaged: the next form.
    }
  }
  return false;
}
