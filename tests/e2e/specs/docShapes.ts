import { expect, type Locator, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { inflateRawSync } from 'node:zlib';

/** Steps shared by the specs of BlueDoc's drawing objects. */

/** `word/document.xml` of a .docx. */
export function documentXml(buf: Buffer): string {
  let eocd = buf.length - 22;
  while (eocd >= 0 && buf.readUInt32LE(eocd) !== 0x06054b50) eocd--;
  let at = buf.readUInt32LE(eocd + 16);
  for (let i = 0; i < buf.readUInt16LE(eocd + 10); i++) {
    const nameLen = buf.readUInt16LE(at + 28);
    if (buf.toString('utf8', at + 46, at + 46 + nameLen) === 'word/document.xml') {
      const local = buf.readUInt32LE(at + 42);
      const start = local + 30 + buf.readUInt16LE(local + 26) + buf.readUInt16LE(local + 28);
      const data = buf.subarray(start, start + buf.readUInt32LE(at + 20));
      return (buf.readUInt16LE(at + 10) === 8 ? inflateRawSync(data) : data).toString('utf8');
    }
    at += 46 + nameLen + buf.readUInt16LE(at + 30) + buf.readUInt16LE(at + 32);
  }
  throw new Error('no document.xml');
}

export async function save(page: Page): Promise<Buffer> {
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  return readFileSync(await (await download).path());
}

export const tab = (page: Page, name: string) =>
  page.getByTestId('ribbon').getByRole('tab', { name, exact: true });

export async function newDocument(page: Page) {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.setViewportSize({ width: 1600, height: 900 });
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
}

/** A drag from (`x`, `y`) by (`dx`, `dy`) on the first page, CSS px. */
export async function drag(page: Page, x: number, y: number, dx: number, dy: number) {
  const box = (await page.locator('canvas').first().boundingBox())!;
  await page.mouse.move(box.x + x, box.y + y);
  await page.mouse.down();
  await page.mouse.move(box.x + x + dx, box.y + y + dy, { steps: 5 });
  await page.mouse.up();
}

/**
 * Where `at` stands once it stands still: the handles are drawn again when the layout of the
 * change arrives, and in between there is no box to read.
 */
export async function boxOf(at: Locator) {
  let box: Awaited<ReturnType<Locator['boundingBox']>> = null;
  await expect
    .poll(async () => {
      const before = box;
      box = await at.boundingBox();
      return box !== null && JSON.stringify(box) === JSON.stringify(before);
    })
    .toBe(true);
  return box!;
}

export async function draw(page: Page, id: string, box: [number, number, number, number]) {
  await tab(page, 'Insert').click();
  await page.getByTestId('shapes-menu').click();
  await page.locator(`[data-shape-preset="${id}"]`).click();
  await drag(page, ...box);
  await expect(tab(page, 'Shape Format')).toHaveAttribute('aria-selected', 'true');
}

/** Opens a saved file from the start screen. */
export async function reopen(page: Page, buffer: Buffer) {
  await page.goto('/doc');
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Open a file' }).click();
  await (
    await chooser
  ).setFiles({
    name: 'shapes.docx',
    mimeType: 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
    buffer,
  });
  await expect(page.getByTestId('caret')).toBeVisible();
}
