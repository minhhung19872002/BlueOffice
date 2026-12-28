import { expect, test, type Page } from '../test';
import { readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { openPresentation } from './slideRibbon';
import { readZip } from './zip';

// BlueSheet and BlueSlide: what was not saved when the app ended is offered the next time.

const here = dirname(fileURLToPath(import.meta.url));
const deck = join(here, '..', '..', 'corpus', 'slide', 'slide-text-bullets.pptx');

const changed = (page: Page) =>
  page.evaluate(() => {
    const e = new Event('beforeunload', { cancelable: true });
    window.dispatchEvent(e);
    return e.defaultPrevented;
  });

/** Ten minutes pass; the keys of the recovery copies there are then. */
async function copiesAfterAWhile(page: Page, ext: string) {
  await page.clock.fastForward(10 * 60_000 + 1000);
  await expect.poll(() => copies(page, ext), { timeout: 30_000 }).toHaveLength(1);
}
const copies = (page: Page, ext: string) =>
  page.evaluate(
    (end) =>
      new Promise<string[]>((done, fail) => {
        const open = indexedDB.open('blueoffice-offline');
        open.onerror = () => fail(open.error);
        open.onsuccess = () => {
          const db = open.result;
          const store = db.objectStoreNames[0];
          if (!store) return done([]);
          const keys = db.transaction(store).objectStore(store).getAllKeys();
          keys.onsuccess = () => {
            db.close();
            done(keys.result.map(String).filter((k) => k.endsWith(end)));
          };
        };
      }),
    ext,
  );

async function saved(page: Page) {
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  return readZip(readFileSync(await (await download).path()));
}

test('BlueSheet offers the workbook that was not saved', async ({ page }) => {
  const ready = async () => {
    await expect(page.locator('[data-app="sheet"]')).toHaveAttribute('aria-busy', 'false');
    await expect(page.getByLabel('Ô đang nhập')).toBeFocused();
  };
  await page.clock.install();
  await page.goto('/sheet');
  await ready();
  await page.keyboard.type('Còn trong bản tự lưu');
  await page.keyboard.press('Enter');
  await copiesAfterAWhile(page, '.xlsx');
  await page.reload();
  await ready();
  const offer = page.getByTestId('recovery');
  await expect(offer).toHaveCount(1);
  expect(await changed(page)).toBe(false);
  await offer.getByRole('button', { name: 'Khôi phục' }).click();
  await expect(offer).toHaveCount(0);
  await ready();
  // In no file yet.
  expect(await changed(page)).toBe(true);
  const parts = await saved(page);
  const text = ['xl/sharedStrings.xml', 'xl/worksheets/sheet1.xml'].map((n) => `${parts.get(n)}`);
  expect(text.join('')).toContain('Còn trong bản tự lưu');
  await expect.poll(() => changed(page)).toBe(false);
  await expect.poll(() => copies(page, '.xlsx')).toEqual([]);
});

test('a recovered copy of an .xlsb asks before parts of the original are left out', async ({
  page,
}) => {
  await page.clock.install();
  await page.goto('/sheet');
  const app = page.locator('[data-app="sheet"]');
  await expect(app).toHaveAttribute('aria-busy', 'false');
  const chooser = page.waitForEvent('filechooser');
  await page.keyboard.press('Control+o');
  await (
    await chooser
  ).setFiles(join(here, '../../../crates/bo-engine/tests/fixtures/pivot-outside.xlsb'));
  await expect(page.getByTestId('lost-notice')).toBeVisible();
  await expect(page.getByLabel('Ô đang nhập')).toBeFocused();
  await page.keyboard.type('mới');
  await page.keyboard.press('Enter');
  await copiesAfterAWhile(page, '.xlsx');
  await page.reload();
  await page.getByTestId('recovery').getByRole('button', { name: 'Khôi phục' }).click();
  await expect(page.getByTestId('lost-notice')).toBeVisible();
  await page.keyboard.press('Control+s');
  await expect(page.getByTestId('lost-warning')).toBeVisible();
  const download = page.waitForEvent('download');
  await page.getByTestId('lost-warning-ok').click();
  const parts = await readZip(readFileSync(await (await download).path()));
  expect([...parts.keys()].filter((n) => n.includes('losses'))).toEqual([]);
});

test('BlueSlide offers the presentation that was not saved', async ({ page }) => {
  await page.clock.install();
  await page.goto('/slide');
  await openPresentation(page, deck);
  const notes = page.getByTestId('notes-editor');
  await notes.click();
  await page.keyboard.insertText('Còn trong bản tự lưu');
  await page.getByTestId('thumb-1').click();
  await expect(page.getByTestId('save-state')).toHaveText('Chưa lưu');
  await copiesAfterAWhile(page, '.pptx');
  await page.reload();
  const offer = page.getByTestId('recovery');
  await expect(offer).toHaveCount(1);
  await offer.getByRole('button', { name: 'Khôi phục' }).click();
  await expect(offer).toHaveCount(0);
  await expect(page.getByTestId('save-state')).toHaveText('Đã tự khôi phục');
  expect(await changed(page)).toBe(true);
  const parts = await saved(page);
  const written = [...parts].filter(([n]) => n.startsWith('ppt/notesSlides/notesSlide'));
  expect(written.map(([, b]) => `${b}`).join('')).toContain('Còn trong bản tự lưu');
  await expect(page.getByTestId('save-state')).toHaveText('Đã lưu');
  await expect.poll(() => copies(page, '.pptx')).toEqual([]);

  // Given up in the bar: gone for good.
  await notes.click();
  await page.keyboard.insertText('Bỏ');
  await page.getByTestId('thumb-1').click();
  await copiesAfterAWhile(page, '.pptx');
  await page.reload();
  await offer.getByRole('button', { name: 'Bỏ qua' }).click();
  await expect(offer).toHaveCount(0);
  await expect.poll(() => copies(page, '.pptx')).toEqual([]);
});
