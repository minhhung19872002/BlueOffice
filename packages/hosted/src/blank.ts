/**
 * Content of a new, empty host file (WOPI `editnew`: the host creates a 0-byte file and opens it,
 * docs/wopi-bluedrive.md §3). The first save writes the real document to the host.
 */
import type { Platform } from '@blueoffice/platform';
import type { HostedApp } from './session';

const fromBase64 = (b64: string): Uint8Array => Uint8Array.from(atob(b64), (c) => c.charCodeAt(0));

export async function blankFile(
  platform: Platform,
  app: HostedApp,
  name: string,
  language?: string,
): Promise<Uint8Array> {
  if (app === 'sheet') {
    const sheet = platform.sheet;
    if (!sheet) throw new Error('blank.sheet');
    await sheet.newWorkbook(name);
    return sheet.save('xlsx', 0);
  }
  const engine = platform.engine;
  await engine.init();
  if (app === 'slide') {
    // One title slide with empty placeholders, as "New presentation" makes.
    const made = await engine.slideCommand({ cmd: 'newDeck', lang: language });
    if (!made.file) throw new Error(made.error ?? 'blank.slide');
    return fromBase64(made.file);
  }
  await engine.newDocument(name);
  return engine.saveDocx();
}
