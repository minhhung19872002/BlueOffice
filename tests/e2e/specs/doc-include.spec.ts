import { expect, test, type Page } from '@playwright/test';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { runDocCommand } from './docRibbon';

// DOC-FIELD-002: INCLUDETEXT takes the content of a file the user picks. CORE-SEC-001: a
// document restricted to comments refuses typing. CORE-PRINT-001: print the selection.

const corpus = join(dirname(fileURLToPath(import.meta.url)), '..', '..', 'corpus', 'doc');
const page1 = (page: Page) => page.locator('.bo-page[data-page="1"]');
const mirror = (page: Page) => page.getByTestId('doc-a11y-mirror');

async function newDocument(page: Page) {
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
}

test('INCLUDETEXT asks for the file and inserts its text; undo removes it', async ({ page }) => {
  await newDocument(page);
  await page.keyboard.insertText('Trước ');
  await page.getByRole('tab', { name: 'Chèn', exact: true }).click();
  await page.getByTestId('building-blocks').click();
  await page.locator('[data-command="insert.field"]').click();
  await page.getByTestId('field-kind').selectOption('INCLUDETEXT');
  await expect(page.getByTestId('field-include-hint')).toBeVisible();
  const chooser = page.waitForEvent('filechooser');
  await page.getByTestId('field-ok').click();
  await (await chooser).setFiles(join(corpus, 'styles-01-headings.docx'));
  await expect(mirror(page).locator('h1, [role="heading"]').first()).toBeVisible();
  await page.keyboard.press('Control+z');
  await expect(mirror(page).locator('h1, [role="heading"]')).toHaveCount(0);
  await expect(mirror(page)).toContainText('Trước');
});

test('comments-only restriction refuses typing until it is stopped', async ({ page }) => {
  await newDocument(page);
  await page.keyboard.insertText('Nội dung');
  await page.getByRole('tab', { name: 'Xem lại' }).click();
  await runDocCommand(page, 'file.protect');
  await page.getByTestId('protect-kind').selectOption('comments');
  await page.getByTestId('protect-start').click();
  await expect(page.getByTestId('protect-stop')).toBeVisible();
  await page.getByTestId('protect-close').click();
  await expect(page.getByTestId('status-restricted')).toBeVisible();
  const box = (await page1(page).boundingBox())!;
  await page.mouse.click(box.x + box.width * 0.5, box.y + box.height * 0.08);
  await page.keyboard.insertText('X');
  await expect(mirror(page)).toContainText('Nội dung');
  await expect(mirror(page)).not.toContainText('X');
  await runDocCommand(page, 'file.protect');
  await page.getByTestId('protect-stop').click();
  await page.getByTestId('protect-close').click();
  await page.mouse.click(box.x + box.width * 0.5, box.y + box.height * 0.08);
  await page.keyboard.insertText('X');
  await expect(mirror(page)).toContainText('X');
});
