import { expect, test, type Page } from '@playwright/test';
import { unfoldGroup } from './docRibbon';

// Insert › Links › Bookmark: add one around the selection, list it, go to it, delete it
// (ECMA-376 Part 1, §17.13.6.2 bookmarkStart).

const cmd = (page: Page, id: string) => page.locator(`[data-command="${id}"]`);

test('Bookmark dialog adds, goes to and deletes a bookmark', async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto('/doc');
  await page.getByTestId('new-document').click();
  await expect(page.getByTestId('caret')).toBeVisible();
  await page.keyboard.type('Alpha beta');
  await page.keyboard.press('Shift+Home');

  await page.getByRole('tab', { name: 'Chèn' }).click();
  await unfoldGroup(page, 'links');
  await cmd(page, 'insert.bookmark').click();
  const dlg = page.getByTestId('bookmark-dialog');
  await expect(dlg).toBeVisible();
  // A name must start with a letter.
  await dlg.getByTestId('bookmark-name').fill('1st');
  await expect(dlg.getByTestId('bookmark-add')).toBeDisabled();
  await expect(dlg.getByTestId('bookmark-invalid')).toBeVisible();
  await dlg.getByTestId('bookmark-name').fill('Start');
  await dlg.getByTestId('bookmark-add').click();
  await expect(dlg).toHaveCount(0);

  // Open the dialog again: the bookmark is listed; Go To and Delete.
  await page.getByRole('tab', { name: 'Chèn' }).click();
  await unfoldGroup(page, 'links');
  await cmd(page, 'insert.bookmark').click();
  await expect(dlg.getByTestId('bookmark-list').locator('option')).toHaveText(['Start']);
  await dlg.getByTestId('bookmark-list').selectOption('Start');
  await dlg.getByTestId('bookmark-go-to').click();
  await dlg.getByTestId('bookmark-delete').click();
  await expect(dlg.getByTestId('bookmark-list').locator('option')).toHaveCount(0);
  expect(errors).toEqual([]);
});
