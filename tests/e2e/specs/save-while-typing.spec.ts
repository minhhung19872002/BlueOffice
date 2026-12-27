import { expect, test, type Page } from '../test';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { openPresentation } from './slideRibbon';

// Saving takes time and typing goes on: only what is in the file counts as saved.

const here = dirname(fileURLToPath(import.meta.url));
const deck = join(here, '..', '..', 'corpus', 'slide', 'slide-text-bullets.pptx');

/** Save asks the browser's file picker, answered here; the disk is slow until `finish`. */
async function slowDisk(page: Page) {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'webdriver', { get: () => false });
    const disk = { writes: 0, finish: () => {} };
    const handle = (name: string) => ({
      name,
      createWritable: async () => ({
        write: async () => {
          disk.writes += 1;
        },
        close: () =>
          new Promise<void>((done) => {
            disk.finish = done;
          }),
      }),
    });
    Object.assign(window, {
      disk,
      // Files are still picked through the page's own input.
      showOpenFilePicker: async () => {
        throw new Error('not here');
      },
      showSaveFilePicker: async (o: { suggestedName: string }) => handle(o.suggestedName),
    });
  });
}
type Disk = { disk: { writes: number; finish: () => void } };
const writes = (page: Page) => page.evaluate(() => (window as unknown as Disk).disk.writes);
const finish = (page: Page) => page.evaluate(() => (window as unknown as Disk).disk.finish());

const atRisk = (page: Page) =>
  page.evaluate(() => {
    const e = new Event('beforeunload', { cancelable: true });
    window.dispatchEvent(e);
    return e.defaultPrevented;
  });

/** Saves, runs `type` while the file is written, and saves once more. */
async function check(page: Page, type: () => Promise<void>) {
  await page.keyboard.press('Control+s');
  await expect.poll(() => writes(page)).toBe(1);
  await type();
  await finish(page);
  await expect(page.getByText(/Đã lưu .+\.(docx|pptx|xlsx)/).first()).toBeVisible();
  expect(await atRisk(page)).toBe(true);
  await page.keyboard.press('Control+s');
  await expect.poll(() => writes(page)).toBe(2);
  await finish(page);
  await expect.poll(() => atRisk(page)).toBe(false);
}

test('BlueDoc: what is typed while the file is written stays unsaved', async ({ page }) => {
  await slowDisk(page);
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.insertText('trước');
  await check(page, () => page.keyboard.insertText(' sau'));
});

test('BlueSlide: what is typed while the file is written stays unsaved', async ({ page }) => {
  await slowDisk(page);
  await page.goto('/slide');
  await openPresentation(page, deck);
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 1 \//);
  await page.getByTestId('notes-editor').click();
  await page.keyboard.press('Control+End');
  await page.keyboard.insertText('trước');
  await check(page, async () => {
    await page.keyboard.insertText(' sau');
    // Out of the notes: the text is in the presentation, no longer a draft of the box.
    await page.getByTestId('thumb-1').click();
    await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 2 \//);
  });
});

test('BlueSheet: what is entered while the file is written stays unsaved', async ({ page }) => {
  await slowDisk(page);
  await page.goto('/sheet');
  await expect(page.locator('[data-app="sheet"]')).toHaveAttribute('aria-busy', 'false');
  await expect(page.getByLabel('Ô đang nhập')).toBeFocused();
  await page.keyboard.type('trước');
  await page.keyboard.press('Enter');
  await check(page, async () => {
    await page.keyboard.type('sau');
    await page.keyboard.press('Enter');
  });
});
