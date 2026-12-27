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
  /** What cut cells are called, for the window that pastes them. */
  cut?: string,
): Promise<boolean> {
  let more: SheetClipData | null = null;
  if (clipboard.writeItems) {
    try {
      more = await host.exec<SheetClipData | null>({
        cmd: 'clipData',
        name,
        ...(cut ? { cut } : {}),
      });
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

/** Cells of another window or program that are the copied ones now. */
export interface TakenCells {
  /** They were cut and are to leave their window: what it calls them. */
  cut: string | null;
  /** They were cut, but their window does not let them go: a copy. */
  stay: boolean;
}

/**
 * Makes the cells or the table on the system clipboard the copied ones of this workbook; null:
 * there is only text. `held`: whether the window that cut cells can still let them go.
 */
export async function takeCells(
  host: SheetHost,
  clipboard: ClipboardAccess,
  held: (cut: string) => Promise<boolean> = async () => false,
): Promise<TakenCells | null> {
  if (!clipboard.read) return null;
  let content: ClipboardContent;
  try {
    content = await clipboard.read();
  } catch {
    return null; // not allowed, or nothing a page may read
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
      const take = { cmd: 'takeClip' as const, ...form };
      const { taken, cut } = await host.exec<{ taken: boolean; cut?: string | null }>(take);
      if (!taken) continue;
      if (!cut) return { cut: null, stay: false };
      if (await held(cut)) return { cut, stay: false };
      await host.exec({ ...take, copy: true });
      return { cut: null, stay: true };
    } catch {
      // Damaged: the next form.
    }
  }
  return null;
}
