import { expect, test, type Page } from '@playwright/test';
import { readFile } from 'node:fs/promises';

// SLIDE-MASTER-001: a built-in theme changes the look of the slides, not only colours and fonts.

test.use({ viewport: { width: 1600, height: 900 } });

const PPTX = 'application/vnd.openxmlformats-officedocument.presentationml.presentation';

const cmd = (page: Page, id: string) => page.locator(`[data-command="${id}"]`).first();

/** The picture goes into the report: looks are checked by eye. */
async function picture(page: Page, name: string) {
  await test.info().attach(name, { body: await page.screenshot(), contentType: 'image/png' });
}

test('each theme gives the slides a look of its own; undo takes it back', async ({ page }) => {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/slide');
  await page.getByTestId('new-presentation').click();
  await expect(page.getByTestId('slide-status')).toHaveText(/^Slide 1/);
  await page.getByRole('tab', { name: 'Design', exact: true }).click();
  const slide = page.getByTestId('slide-overlay');
  const shot = async () => (await slide.screenshot()).toString('base64');
  const plain = await shot();
  const seen = new Set([plain]);
  for (const id of ['harbor', 'lotus', 'bamboo', 'ember', 'slate']) {
    await cmd(page, `design.theme.${id}`).click();
    await page.mouse.move(5, 895);
    await expect.poll(async () => seen.has(await shot())).toBe(false);
    seen.add(await shot());
    await picture(page, `slide-theme-${id}`);
    const download = page.waitForEvent('download');
    await page.keyboard.press('Control+s');
    const body = await readFile(await (await download).path());
    // For a look at the file in other applications.
    await test.info().attach(`slide-theme-${id}.pptx`, { body, contentType: PPTX });
  }
  for (let i = 0; i < 5; i++) await page.keyboard.press('Control+z');
  await expect.poll(shot).toBe(plain);
});
