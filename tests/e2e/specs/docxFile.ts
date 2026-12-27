import type { Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { inflateRawSync } from 'node:zlib';

/** Entries of a zip (stored or deflated), by name. */
export function zipEntries(buf: Buffer): Map<string, () => Buffer> {
  const out = new Map<string, () => Buffer>();
  let end = buf.length - 22;
  while (end >= 0 && buf.readUInt32LE(end) !== 0x06054b50) end--;
  const count = buf.readUInt16LE(end + 10);
  let at = buf.readUInt32LE(end + 16);
  for (let i = 0; i < count; i++) {
    const method = buf.readUInt16LE(at + 10);
    const size = buf.readUInt32LE(at + 20);
    const nameLen = buf.readUInt16LE(at + 28);
    const local = buf.readUInt32LE(at + 42);
    const start = local + 30 + buf.readUInt16LE(local + 26) + buf.readUInt16LE(local + 28);
    const data = buf.subarray(start, start + size);
    out.set(buf.toString('utf8', at + 46, at + 46 + nameLen), () =>
      method === 8 ? inflateRawSync(data) : Buffer.from(data),
    );
    at += 46 + nameLen + buf.readUInt16LE(at + 30) + buf.readUInt16LE(at + 32);
  }
  return out;
}

/** The open document, saved: the entries of its file. */
export async function savedDocx(page: Page): Promise<Map<string, () => Buffer>> {
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  return zipEntries(readFileSync(await (await download).path()));
}
