// Workbooks of the binary formats: how they look, and the warning before parts that are not read
// are left out of a saved file.
import { expect, test, type Page } from '@playwright/test';
import { fileURLToPath } from 'node:url';

const fixture = (name: string) =>
  fileURLToPath(new URL(`../../../crates/bo-engine/tests/fixtures/${name}`, import.meta.url));

async function open(page: Page, name: string) {
  await page.addInitScript(() => localStorage.setItem('blueoffice.language', 'en-US'));
  await page.goto('/sheet');
  await expect(page.getByTestId('sheet-canvas')).toHaveAttribute('data-rendered', /\d+/);
  const chooser = page.waitForEvent('filechooser');
  await page.keyboard.press('Control+o');
  await (await chooser).setFiles(fixture(name));
}

test('an .xls with charts and pictures warns before they are lost', async ({ page }) => {
  await open(page, 'parts.xls');
  const notice = page.getByTestId('lost-notice');
  await expect(notice).toContainText('charts');
  await expect(notice).toContainText('pictures');
  await notice.getByRole('button').click();
  await expect(notice).toHaveCount(0);

  // Cancel: nothing is written.
  let files = 0;
  page.on('download', () => (files += 1));
  await page.keyboard.press('Control+s');
  const warning = page.getByTestId('lost-warning');
  await expect(warning).toContainText('charts');
  await page.keyboard.press('Escape');
  await expect(warning).toHaveCount(0);
  expect(files).toBe(0);

  // OK: written, and not asked again.
  await page.keyboard.press('Control+s');
  let download = page.waitForEvent('download');
  await page.getByTestId('lost-warning-ok').click();
  expect((await download).suggestedFilename()).toBe('parts.xlsx');
  download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  await download;
  await expect(warning).toHaveCount(0);
});

test('an .xls opens on its sheet with its look and saves without a question', async ({ page }) => {
  await open(page, 'look.xls');
  await expect(page.getByRole('tab', { name: 'Second sheet' })).toHaveAttribute(
    'aria-selected',
    'true',
  );
  await expect(page.getByTestId('lost-notice')).toHaveCount(0);
  await page.getByRole('tab', { name: 'Look', exact: true }).click();
  await page.getByLabel(/^(Hộp tên|Name [Bb]ox)$/).fill('A1');
  await page.getByLabel(/^(Hộp tên|Name [Bb]ox)$/).press('Enter');
  await expect(page.getByTestId('sheet-font-name')).toHaveValue('Arial');
  const download = page.waitForEvent('download');
  await page.keyboard.press('Control+s');
  await download;
  await expect(page.getByTestId('lost-warning')).toHaveCount(0);
});
