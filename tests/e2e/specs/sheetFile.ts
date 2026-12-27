import type { Locator, Page } from '@playwright/test';

/** File › Open: the file commands of BlueSheet are on the File screen, not on Home. */
export async function clickOpen(page: Page): Promise<void> {
  await page.getByTestId('file-tab').click();
  const screen = page.getByTestId('backstage');
  await screen
    .getByRole('navigation')
    .getByRole('button', { name: /^(Mở|Open)$/ })
    .click();
  await screen.locator('[data-command="file.open"]').click();
}

/** File › New › new workbook. */
export async function clickNew(page: Page): Promise<void> {
  await page.getByTestId('file-tab').click();
  const screen = page.getByTestId('backstage');
  await screen
    .getByRole('navigation')
    .getByRole('button', { name: /^(Mới|New)$/ })
    .click();
  await screen.locator('[data-command="file.new"]').click();
}

/** Save, Undo and Redo: buttons of the title bar. */
export const titleBar = (page: Page, id: 'file.save' | 'edit.undo' | 'edit.redo'): Locator =>
  page.locator(`[data-command="qat:${id}"]`);
